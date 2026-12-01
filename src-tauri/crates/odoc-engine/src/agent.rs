use crate::error::EngineError;
use crate::local_refs::{read_reference_folder_file, search_reference_folders};
use crate::prompt::{agent_tool_definitions, build_system_prompt};
use crate::types::{AgentEvent, AgentTurnInput, AgentTurnOutcome, ToolTrace};
use odoc_lint::{CheckupReport, checkup_document, format_metrics_report};
use odoc_llm::{
    ChatMessage, ChatRequest, LlmError, LlmProvider, TokenUsage, ToolCall, ToolDefinition,
};
use odoc_model::{DocumentType, Header, ODoc, OfficialDate, Signer, apply_markdown};
use odoc_skill::SkillRegistry;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc::Sender;

const MAX_AGENT_STEPS: usize = 14;
const MAX_HISTORY_TURNS: usize = 16;
const STEP_TIMEOUT: Duration = Duration::from_secs(300);

pub struct WritingAgent<'a, P: LlmProvider + ?Sized> {
    skills: &'a SkillRegistry,
    provider: &'a P,
}

impl<'a, P: LlmProvider + ?Sized> WritingAgent<'a, P> {
    pub const fn new(skills: &'a SkillRegistry, provider: &'a P) -> Self {
        Self { skills, provider }
    }

    /// Executes one conversational turn, autonomously calling Skill / draft / checkup tools
    /// until the assistant delivers its final response.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] on invalid input, cancellation, security violations, or model errors.
    #[allow(clippy::too_many_lines)]
    pub async fn run_turn(
        &self,
        input: AgentTurnInput,
        event_sender: Option<Sender<AgentEvent>>,
    ) -> Result<AgentTurnOutcome, EngineError> {
        if input.user_message.trim().is_empty() {
            return Err(EngineError::InvalidInput);
        }
        let effective_security = input
            .references
            .iter()
            .filter_map(|reference| reference.security_level)
            .fold(input.document.meta.security_level, std::cmp::max);
        if !effective_security.allows_remote_provider() && !self.provider.capabilities().is_local {
            return Err(LlmError::RemoteProviderBlocked.into());
        }

        let mut document = input.document;
        document.meta.security_level = effective_security;
        let mut current_markdown = input.current_markdown;
        let mut current_genre = input.declared_genre;
        let mut draft_updated = false;
        let mut latest_checkup: Option<CheckupReport> = None;
        let mut tool_traces: Vec<ToolTrace> = Vec::new();
        let mut total_usage = TokenUsage::default();

        let system_prompt = build_system_prompt(
            self.skills,
            input.writing_mode,
            &document.body.title.text,
            &current_markdown,
            current_genre.as_deref(),
            &input.references,
            &input.reference_folders,
            input.allow_skill_scripts,
        );

        let mut messages = vec![ChatMessage::system(system_prompt)];
        let history_start = input.history.len().saturating_sub(MAX_HISTORY_TURNS);
        for turn in &input.history[history_start..] {
            if turn.content.trim().is_empty() {
                continue;
            }
            if turn.role == "user" {
                messages.push(ChatMessage::user(turn.content.clone()));
            } else if turn.role == "assistant" {
                messages.push(ChatMessage::assistant(turn.content.clone()));
            }
        }
        messages.push(ChatMessage::user(input.user_message.clone()));

        let tools = agent_tool_definitions(
            input.allow_skill_scripts,
            !input.reference_folders.is_empty(),
        );
        let mut use_tools = self.provider.capabilities().tool_calling;
        let mut final_text = String::new();

        for step in 0..MAX_AGENT_STEPS {
            emit(
                event_sender.as_ref(),
                AgentEvent::Thinking {
                    message: if step == 0 {
                        "正在理解需求并选择写作技能…".to_owned()
                    } else {
                        "正在整理参考内容并推进写作…".to_owned()
                    },
                },
            )
            .await?;

            let active_tools = if use_tools { tools.clone() } else { Vec::new() };
            let step_result = self
                .stream_step(
                    &messages,
                    active_tools,
                    effective_security,
                    event_sender.as_ref(),
                )
                .await;

            let (step_text, step_calls, step_usage) = match step_result {
                Ok(result) => result,
                // Graceful fallback for older OpenAI-compatible gateways that reject `tools`.
                Err(EngineError::Llm(LlmError::HttpStatus(400 | 404 | 422)))
                    if use_tools && step == 0 =>
                {
                    use_tools = false;
                    inject_fallback_skill_context(&mut messages, self.skills);
                    self.stream_step(
                        &messages,
                        Vec::new(),
                        effective_security,
                        event_sender.as_ref(),
                    )
                    .await?
                }
                Err(error) => return Err(error),
            };

            if let Some(usage) = step_usage {
                total_usage.prompt_tokens = total_usage
                    .prompt_tokens
                    .saturating_add(usage.prompt_tokens);
                total_usage.completion_tokens = total_usage
                    .completion_tokens
                    .saturating_add(usage.completion_tokens);
                total_usage.total_tokens =
                    total_usage.total_tokens.saturating_add(usage.total_tokens);
            }

            if step_calls.is_empty() {
                final_text = step_text;
                break;
            }

            messages.push(ChatMessage::assistant_with_tools(
                step_text,
                step_calls.clone(),
            ));

            for call in step_calls {
                let summary = summarize_tool_call(&call);
                emit(
                    event_sender.as_ref(),
                    AgentEvent::ToolStarted {
                        tool_name: call.name.clone(),
                        summary: summary.clone(),
                    },
                )
                .await?;

                let exec = self
                    .execute_tool(
                        &call,
                        &mut document,
                        &mut current_markdown,
                        &mut current_genre,
                        &mut draft_updated,
                        &mut latest_checkup,
                        &input.references,
                        &input.reference_folders,
                        input.allow_skill_scripts,
                        event_sender.as_ref(),
                    )
                    .await?;

                tool_traces.push(ToolTrace {
                    tool_name: call.name.clone(),
                    summary: exec.summary.clone(),
                    ok: exec.ok,
                });
                emit(
                    event_sender.as_ref(),
                    AgentEvent::ToolFinished {
                        tool_name: call.name.clone(),
                        summary: exec.summary,
                        ok: exec.ok,
                    },
                )
                .await?;

                messages.push(ChatMessage::tool_result(call.id, call.name, exec.output));
            }

            if step + 1 == MAX_AGENT_STEPS {
                return Err(EngineError::MaxStepsExceeded);
            }
        }

        // If the draft changed during this turn, guarantee a fresh checkup report.
        if draft_updated && latest_checkup.is_none() {
            let report = checkup_document(&document, current_genre.as_deref());
            emit(
                event_sender.as_ref(),
                AgentEvent::CheckupUpdated {
                    report: Box::new(report.clone()),
                },
            )
            .await?;
            latest_checkup = Some(report);
        }

        if final_text.trim().is_empty() && draft_updated {
            final_text = format!(
                "已将《{}》写入右侧文稿画布，请查看正文与体检结果，如需修改直接告诉我即可。",
                document.body.title.text.trim()
            );
        }

        let outcome = AgentTurnOutcome {
            assistant_message: final_text,
            tool_traces,
            draft_updated,
            title: document.body.title.text.clone(),
            markdown: current_markdown,
            document,
            genre: current_genre,
            checkup: latest_checkup,
            usage: total_usage,
        };

        emit(
            event_sender.as_ref(),
            AgentEvent::Completed {
                outcome: Box::new(outcome.clone()),
            },
        )
        .await?;

        Ok(outcome)
    }

    async fn stream_step(
        &self,
        messages: &[ChatMessage],
        tools: Vec<ToolDefinition>,
        security_level: odoc_model::SecurityLevel,
        event_sender: Option<&Sender<AgentEvent>>,
    ) -> Result<(String, Vec<ToolCall>, Option<TokenUsage>), EngineError> {
        let request = ChatRequest {
            messages: messages.to_vec(),
            temperature: Some(0.35),
            max_tokens: Some(8192),
            json_mode: false,
            security_level,
            tools,
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let producer = self.provider.chat_stream(request, tx);
        tokio::pin!(producer);

        let mut text = String::new();
        let mut usage: Option<TokenUsage> = None;
        let mut pending_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();

        let cancelled = async {
            if let Some(sender) = event_sender {
                sender.closed().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::pin!(cancelled);

        let stream_loop = async {
            loop {
                tokio::select! {
                    () = &mut cancelled => return Err(EngineError::Cancelled),
                    result = &mut producer => {
                        result?;
                        rx.close();
                        while let Some(delta) = rx.recv().await {
                            consume_delta(
                                delta,
                                &mut text,
                                &mut usage,
                                &mut pending_calls,
                                event_sender,
                            ).await?;
                        }
                        break;
                    }
                    maybe_delta = rx.recv() => {
                        if let Some(delta) = maybe_delta {
                            consume_delta(
                                delta,
                                &mut text,
                                &mut usage,
                                &mut pending_calls,
                                event_sender,
                            ).await?;
                        } else {
                            (&mut producer).await?;
                            break;
                        }
                    }
                }
            }
            Ok::<(), EngineError>(())
        };

        tokio::time::timeout(STEP_TIMEOUT, stream_loop)
            .await
            .map_err(|_| EngineError::Llm(LlmError::Timeout))??;

        let tool_calls = pending_calls
            .into_iter()
            .enumerate()
            .filter_map(|(pos, (_, (id, name, args)))| {
                if name.trim().is_empty() {
                    return None;
                }
                Some(ToolCall {
                    id: if id.trim().is_empty() {
                        format!("call_{pos}")
                    } else {
                        id
                    },
                    name,
                    arguments: if args.trim().is_empty() {
                        "{}".to_owned()
                    } else {
                        args
                    },
                })
            })
            .collect();

        Ok((text, tool_calls, usage))
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    async fn execute_tool(
        &self,
        call: &ToolCall,
        document: &mut ODoc,
        current_markdown: &mut String,
        current_genre: &mut Option<String>,
        draft_updated: &mut bool,
        latest_checkup: &mut Option<CheckupReport>,
        references: &[crate::types::ReferenceAttachment],
        reference_folders: &[PathBuf],
        allow_skill_scripts: bool,
        event_sender: Option<&Sender<AgentEvent>>,
    ) -> Result<ToolExecution, EngineError> {
        let args: serde_json::Value =
            serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));

        match call.name.as_str() {
            "list_skill_files" => {
                let skill_id = args
                    .get("skill_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let subdir = args.get("subdir").and_then(serde_json::Value::as_str);
                let Some(skill) = self.skills.get(skill_id) else {
                    return Ok(ToolExecution::err(
                        format!("未找到技能 {skill_id}"),
                        format!("错误：未找到名为 `{skill_id}` 的已启用技能。"),
                    ));
                };
                let files = skill.list_files(subdir);
                let listing = files
                    .iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolExecution::ok(
                    format!("列出 {skill_id} 文件（{} 个）", files.len()),
                    if listing.is_empty() {
                        "该目录下没有可读文件。".to_owned()
                    } else {
                        listing
                    },
                ))
            }

            "read_skill_file" => {
                let skill_id = args
                    .get("skill_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let path = args
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let start_line = args
                    .get("start_line")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok());
                let end_line = args
                    .get("end_line")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok());
                let Some(skill) = self.skills.get(skill_id) else {
                    return Ok(ToolExecution::err(
                        format!("未找到技能 {skill_id}"),
                        format!("错误：未找到技能 `{skill_id}`。"),
                    ));
                };
                match skill.read_file(path, start_line, end_line) {
                    Ok(slice) => {
                        let header = format!(
                            "[文件：{}/{} | 第 {}-{} 行 / 共 {} 行{}]\n\n",
                            skill_id,
                            slice.path,
                            slice.start_line,
                            slice.end_line,
                            slice.total_lines,
                            if slice.truncated {
                                "（已分段，可传 start_line 继续读取）"
                            } else {
                                ""
                            }
                        );
                        Ok(ToolExecution::ok(
                            format!("读取 {skill_id}/{}", slice.path),
                            format!("{header}{}", slice.content),
                        ))
                    }
                    Err(error) => Ok(ToolExecution::err(
                        format!("读取 {skill_id}/{path} 失败"),
                        format!("读取失败：{error}"),
                    )),
                }
            }

            "read_skill_section" => {
                let skill_id = args
                    .get("skill_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let path = args
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let heading = args
                    .get("heading")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let Some(skill) = self.skills.get(skill_id) else {
                    return Ok(ToolExecution::err(
                        format!("未找到技能 {skill_id}"),
                        format!("错误：未找到技能 `{skill_id}`。"),
                    ));
                };
                match skill.read_section(path, heading) {
                    Ok(Some(slice)) => Ok(ToolExecution::ok(
                        format!("读取 {skill_id}/{}「{heading}」节", slice.path),
                        format!(
                            "[文件：{}/{} | 章节「{heading}」第 {}-{} 行]\n\n{}",
                            skill_id, slice.path, slice.start_line, slice.end_line, slice.content
                        ),
                    )),
                    Ok(None) => Ok(ToolExecution::err(
                        format!("未匹配章节「{heading}」"),
                        format!(
                            "未在 `{path}` 中找到包含“{heading}”的标题，请用 `read_skill_file` 分行查看目录。"
                        ),
                    )),
                    Err(error) => Ok(ToolExecution::err(
                        format!("读取章节失败：{path}"),
                        format!("读取失败：{error}"),
                    )),
                }
            }

            "read_reference" => {
                let index = args
                    .get("index")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(usize::MAX);
                let Some(item) = references.get(index) else {
                    return Ok(ToolExecution::err(
                        format!("参考材料 {index} 不存在"),
                        format!(
                            "错误：参考材料编号 {index} 越界，当前共有 {} 份。",
                            references.len()
                        ),
                    ));
                };
                let start_char = args
                    .get("start_char")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(0);
                let length = args
                    .get("length")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(6000)
                    .clamp(500, 12_000);
                let total = item.content.chars().count();
                let snippet: String = item.content.chars().skip(start_char).take(length).collect();
                let end_char = (start_char + snippet.chars().count()).min(total);
                Ok(ToolExecution::ok(
                    format!("查阅参考材料：{}", item.label),
                    format!(
                        "[参考材料：{} | 字符 {}-{} / 共 {} 字]\n\n{}",
                        item.label, start_char, end_char, total, snippet
                    ),
                ))
            }

            "search_local_refs" => {
                let query = args
                    .get("query")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("*");
                let limit = args
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(8);
                let result = search_reference_folders(reference_folders, query, limit);
                let label = if query.trim().is_empty() || query.trim() == "*" {
                    "浏览本地参考目录".to_owned()
                } else {
                    format!("检索本地参考目录「{}」", query.trim())
                };
                Ok(ToolExecution::ok(label, result))
            }

            "read_local_ref" => {
                let folder_index = args
                    .get("folder_index")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(usize::MAX);
                let path = args
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let start_line = args
                    .get("start_line")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok());
                let end_line = args
                    .get("end_line")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok());
                match read_reference_folder_file(
                    reference_folders,
                    folder_index,
                    path,
                    start_line,
                    end_line,
                ) {
                    Ok(slice) => {
                        let header = format!(
                            "[本地参考材料 #{} / {} | 第 {}-{} 行 / 共 {} 行{}]\n\n",
                            slice.folder_index,
                            slice.path,
                            slice.start_line,
                            slice.end_line,
                            slice.total_lines,
                            if slice.truncated {
                                "（已分段，可传 start_line 继续读取）"
                            } else {
                                ""
                            }
                        );
                        Ok(ToolExecution::ok(
                            format!("读取本地参考：{}", slice.path),
                            format!("{header}{}", slice.content),
                        ))
                    }
                    Err(error) => Ok(ToolExecution::err(
                        format!("读取本地参考失败：{path}"),
                        format!("读取失败：{error}"),
                    )),
                }
            }

            "update_draft" => {
                let title = args
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim();
                let markdown = args
                    .get("markdown")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if markdown.trim().is_empty() {
                    return Ok(ToolExecution::err(
                        "写入正文为空".to_owned(),
                        "错误：markdown 正文不能为空。".to_owned(),
                    ));
                }

                apply_markdown(document, (!title.is_empty()).then_some(title), markdown);
                if let Some(genre) = args
                    .get("genre")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    *current_genre = Some(genre.to_owned());
                    document.meta.doc_type = map_genre_to_doc_type(genre);
                }
                if let Some(recipients) = args
                    .get("main_recipients")
                    .and_then(serde_json::Value::as_array)
                {
                    let parsed = recipients
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>();
                    if !parsed.is_empty() {
                        document.body.main_recipients = parsed;
                    }
                }
                if let Some(doc_no) = args
                    .get("document_number")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    let header = document.header.get_or_insert_with(default_header);
                    header.document_number = Some(doc_no.to_owned());
                }
                if let Some(authority) = args
                    .get("issuing_authority")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    let header = document.header.get_or_insert_with(default_header);
                    authority.clone_into(&mut header.issuing_authority_mark);
                }
                if let Some(signer) = args
                    .get("signer")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    document.body.signer = Some(Signer {
                        id: format!("signer-{}", uuid::Uuid::new_v4()),
                        authority: signer.to_owned(),
                        representative: None,
                    });
                }
                if let Some(date) = args
                    .get("date")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    document.body.date = Some(OfficialDate {
                        id: format!("date-{}", uuid::Uuid::new_v4()),
                        value: date.to_owned(),
                    });
                }

                document.revision = document.revision.saturating_add(1);
                markdown.trim().clone_into(current_markdown);
                *draft_updated = true;

                let report = checkup_document(document, current_genre.as_deref());
                *latest_checkup = Some(report.clone());

                emit(
                    event_sender,
                    AgentEvent::DraftUpdated {
                        title: document.body.title.text.clone(),
                        markdown: current_markdown.clone(),
                        document: Box::new(document.clone()),
                        genre: current_genre.clone(),
                    },
                )
                .await?;
                emit(
                    event_sender,
                    AgentEvent::CheckupUpdated {
                        report: Box::new(report.clone()),
                    },
                )
                .await?;

                Ok(ToolExecution::ok(
                    format!(
                        "已写入《{}》（{} 字）",
                        document.body.title.text.trim(),
                        report.char_count
                    ),
                    format!(
                        "已成功更新右侧文稿《{}》，当前 {} 字，检出 {} 处待补占位符，{} 项硬冲突。",
                        document.body.title.text.trim(),
                        report.char_count,
                        report.placeholders.len(),
                        report.hard_conflict_count
                    ),
                ))
            }

            "check_gongwen_params" => {
                let genre_arg = args
                    .get("genre")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
                    .or_else(|| current_genre.clone());
                if let Some(g) = &genre_arg {
                    *current_genre = Some(g.clone());
                }
                let report = checkup_document(document, genre_arg.as_deref());
                *latest_checkup = Some(report.clone());
                emit(
                    event_sender,
                    AgentEvent::CheckupUpdated {
                        report: Box::new(report.clone()),
                    },
                )
                .await?;

                let mut text_out = report.metrics.as_ref().map_or_else(
                    || "当前文稿为空，尚无法计算参数。".to_owned(),
                    format_metrics_report,
                );
                if !report.placeholders.is_empty() {
                    text_out.push_str("\n【占位符汇总】\n");
                    for item in &report.placeholders {
                        let _ = writeln!(text_out, "- 第 {} 行：{}", item.line, item.raw);
                    }
                }
                if !report.findings.is_empty() {
                    text_out.push_str("\n【错别字与格式提示】\n");
                    for item in &report.findings {
                        let _ = writeln!(text_out, "- {}", item.message);
                    }
                }
                let label = genre_arg.as_deref().unwrap_or("自动匹配");
                Ok(ToolExecution::ok(
                    format!(
                        "完成公文参数体检（{label} · {} 项硬冲突）",
                        report.hard_conflict_count
                    ),
                    text_out,
                ))
            }

            "run_skill_script" => {
                if !allow_skill_scripts {
                    return Ok(ToolExecution::err(
                        "技能脚本执行未开启".to_owned(),
                        "用户未启用技能脚本执行，请使用内置 `check_gongwen_params` 工具。"
                            .to_owned(),
                    ));
                }
                let skill_id = args
                    .get("skill_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let script = args
                    .get("script")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let Some(skill) = self.skills.get(skill_id) else {
                    return Ok(ToolExecution::err(
                        format!("未找到技能 {skill_id}"),
                        format!("错误：未找到技能 `{skill_id}`。"),
                    ));
                };
                let temp_path =
                    std::env::temp_dir().join(format!("bingbi-draft-{}.md", uuid::Uuid::new_v4()));
                let draft_payload = if document.body.title.text.trim().is_empty() {
                    current_markdown.clone()
                } else {
                    format!(
                        "# {}\n\n{}",
                        document.body.title.text.trim(),
                        current_markdown
                    )
                };
                let _ = std::fs::write(&temp_path, draft_payload);
                let raw_args: Vec<String> = args
                    .get("args")
                    .and_then(serde_json::Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(|arg| {
                                if arg == "{draft}" {
                                    temp_path.to_string_lossy().into_owned()
                                } else {
                                    arg.to_owned()
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let result = skill.run_python_script(script, &raw_args);
                let _ = std::fs::remove_file(&temp_path);
                match result {
                    Ok(output) => Ok(ToolExecution::ok(
                        format!("执行脚本 {skill_id}/{script}"),
                        output,
                    )),
                    Err(error) => Ok(ToolExecution::err(
                        format!("脚本执行失败：{script}"),
                        format!("执行失败：{error}"),
                    )),
                }
            }

            other => Ok(ToolExecution::err(
                format!("未知工具 {other}"),
                format!("错误：工具 `{other}` 不存在。"),
            )),
        }
    }
}

struct ToolExecution {
    ok: bool,
    summary: String,
    output: String,
}

impl ToolExecution {
    fn ok(summary: String, output: String) -> Self {
        Self {
            ok: true,
            summary,
            output,
        }
    }

    fn err(summary: String, output: String) -> Self {
        Self {
            ok: false,
            summary,
            output,
        }
    }
}

async fn consume_delta(
    delta: odoc_llm::ChatDelta,
    text: &mut String,
    usage: &mut Option<TokenUsage>,
    pending_calls: &mut BTreeMap<usize, (String, String, String)>,
    event_sender: Option<&Sender<AgentEvent>>,
) -> Result<(), EngineError> {
    if delta.usage.is_some() {
        *usage = delta.usage;
    }
    if !delta.content.is_empty() {
        text.push_str(&delta.content);
        emit(
            event_sender,
            AgentEvent::TextDelta {
                content: delta.content,
            },
        )
        .await?;
    }
    for call_delta in delta.tool_calls {
        let entry = pending_calls
            .entry(call_delta.index)
            .or_insert_with(|| (String::new(), String::new(), String::new()));
        if let Some(id) = call_delta.id
            && !id.is_empty()
        {
            entry.0 = id;
        }
        if let Some(name) = call_delta.name
            && !name.is_empty()
        {
            entry.1.push_str(&name);
        }
        if !call_delta.arguments_delta.is_empty() {
            entry.2.push_str(&call_delta.arguments_delta);
        }
    }
    Ok(())
}

async fn emit(sender: Option<&Sender<AgentEvent>>, event: AgentEvent) -> Result<(), EngineError> {
    if let Some(sender) = sender {
        sender
            .send(event)
            .await
            .map_err(|_| EngineError::Cancelled)?;
    }
    Ok(())
}

fn summarize_tool_call(call: &ToolCall) -> String {
    let args: serde_json::Value =
        serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));
    match call.name.as_str() {
        "list_skill_files" => {
            let skill = args
                .get("skill_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("技能");
            format!("查看 {skill} 文件列表")
        }
        "read_skill_file" => {
            let skill = args
                .get("skill_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("技能");
            let path = args
                .get("path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            format!("阅读 {skill}/{path}")
        }
        "read_skill_section" => {
            let path = args
                .get("path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let heading = args
                .get("heading")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            format!("按需读取 {path}「{heading}」")
        }
        "read_reference" => "查阅附带的参考材料".to_owned(),
        "search_local_refs" => {
            let query = args
                .get("query")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("*")
                .trim();
            if query.is_empty() || query == "*" {
                "浏览本地参考目录文件清单".to_owned()
            } else {
                format!("检索本地参考目录「{query}」")
            }
        }
        "read_local_ref" => {
            let path = args
                .get("path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("本地文件");
            format!("读取本地参考 {path}")
        }
        "update_draft" => {
            let title = args
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("公文");
            format!("更新文稿《{title}》")
        }
        "check_gongwen_params" => {
            let genre = args
                .get("genre")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("自动匹配");
            format!("运行公文参数体检（{genre}）")
        }
        "run_skill_script" => {
            let script = args
                .get("script")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("脚本");
            format!("运行技能脚本 {script}")
        }
        other => format!("调用工具 {other}"),
    }
}

fn inject_fallback_skill_context(messages: &mut [ChatMessage], skills: &SkillRegistry) {
    let Some(system) = messages.first_mut() else {
        return;
    };
    system.content.push_str(
        "\n\n【降级说明】当前模型不支持工具调用，请在回复中直接输出完整骨架或完整公文正文。\n",
    );
    for skill in skills.iter().take(2) {
        if let Ok(body) = skill.read_manifest_body() {
            system.content.push_str("\n---\n技能指南（");
            system.content.push_str(&skill.summary().id);
            system.content.push_str("）：\n");
            let clipped: String = body.chars().take(6000).collect();
            system.content.push_str(&clipped);
            system.content.push('\n');
        }
    }
}

fn default_header() -> Header {
    Header {
        id: format!("header-{}", uuid::Uuid::new_v4()),
        issuing_authority_mark: String::new(),
        document_number: None,
        signer: None,
    }
}

fn map_genre_to_doc_type(genre: &str) -> DocumentType {
    match genre.trim() {
        "通知" => DocumentType::Notice,
        "请示" => DocumentType::Request,
        "报告" | "调研报告" => DocumentType::Report,
        "批复" => DocumentType::Reply,
        "函" | "复函" => DocumentType::Letter,
        "纪要" | "会议纪要" => DocumentType::Minutes,
        "决定" => DocumentType::Decision,
        "工作方案" => DocumentType::WorkPlan,
        "领导讲话" | "讲话稿" => DocumentType::Speech,
        "经验总结" | "总结" => DocumentType::Summary,
        "工作意见" | "意见" => DocumentType::WorkReport,
        "经验材料" => DocumentType::Presentation,
        "短经验材料" | "简报" => DocumentType::Briefing,
        _ => DocumentType::Other,
    }
}
