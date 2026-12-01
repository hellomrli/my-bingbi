mod agent;
mod error;
mod local_refs;
mod prompt;
mod types;

pub use agent::WritingAgent;
pub use error::EngineError;
pub use local_refs::{
    LocalRefHit, LocalRefSlice, read_reference_folder_file, search_reference_folders,
};
pub use types::{
    AgentEvent, AgentTurnInput, AgentTurnOutcome, ConversationMessage, ReferenceAttachment,
    ToolTrace, WritingMode,
};

/// Emits the frontend declarations owned by this crate.
pub fn typescript_bindings() -> String {
    use ts_rs::TS;

    let declarations = [
        WritingMode::decl(),
        ReferenceAttachment::decl(),
        ToolTrace::decl(),
        ConversationMessage::decl(),
        AgentTurnOutcome::decl(),
        AgentEvent::decl(),
    ];
    format!(
        "// This file is generated from src-tauri/crates/odoc-engine. Do not edit by hand.\n\n\
         import type {{ ODoc, SecurityLevel }} from \"./bindings\";\n\
         import type {{ CheckupReport }} from \"./lint\";\n\
         import type {{ TokenUsage }} from \"./llm\";\n\nexport {}\n",
        declarations.join("\n\nexport ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use odoc_llm::{
        Capabilities, ChatDelta, ChatRequest, ChatResponse, LlmError, LlmProvider, ToolCallDelta,
    };
    use odoc_model::ODoc;
    use odoc_skill::SkillRegistry;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::mpsc::Sender;

    struct MockAgentProvider {
        step: AtomicUsize,
    }

    #[async_trait]
    impl LlmProvider for MockAgentProvider {
        fn id(&self) -> &'static str {
            "mock"
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                streaming: true,
                json_mode: true,
                tool_calling: true,
                embeddings: false,
                context_window: None,
                is_local: true,
            }
        }

        async fn chat(&self, _request: ChatRequest) -> Result<ChatResponse, LlmError> {
            Err(LlmError::Unsupported)
        }

        async fn chat_stream(
            &self,
            _request: ChatRequest,
            sender: Sender<ChatDelta>,
        ) -> Result<(), LlmError> {
            let current = self.step.fetch_add(1, Ordering::SeqCst);
            match current {
                0 => {
                    let _ =
                        sender
                            .send(ChatDelta {
                                content: String::new(),
                                finish_reason: Some("tool_calls".to_owned()),
                                usage: None,
                                tool_calls: vec![ToolCallDelta {
                                    index: 0,
                                    id: Some("c1".to_owned()),
                                    name: Some("read_skill_file".to_owned()),
                                    arguments_delta:
                                        r#"{"skill_id":"lieflat-gongwen","path":"SKILL.md"}"#
                                            .to_owned(),
                                }],
                            })
                            .await;
                }
                1 => {
                    let _ = sender
                        .send(ChatDelta {
                            content: String::new(),
                            finish_reason: Some("tool_calls".to_owned()),
                            usage: None,
                            tool_calls: vec![ToolCallDelta {
                                index: 0,
                                id: Some("c2".to_owned()),
                                name: Some("update_draft".to_owned()),
                                arguments_delta: serde_json::json!({
                                    "title": "关于社区错时服务便民做法的经验材料",
                                    "genre": "短经验材料",
                                    "markdown": "近年来，某街道便民服务中心推出晚间延时服务，新增服务窗口【待补：数量】个。\n\n“以前请假办事来回折腾，现在下班顺路十分钟就办完了。”居民李阿姨笑着说道。"
                                })
                                .to_string(),
                            }],
                        })
                        .await;
                }
                2 => {
                    let _ = sender
                        .send(ChatDelta {
                            content: String::new(),
                            finish_reason: Some("tool_calls".to_owned()),
                            usage: None,
                            tool_calls: vec![ToolCallDelta {
                                index: 0,
                                id: Some("c3".to_owned()),
                                name: Some("check_gongwen_params".to_owned()),
                                arguments_delta: r#"{"genre":"短经验材料"}"#.to_owned(),
                            }],
                        })
                        .await;
                }
                _ => {
                    let _ = sender
                        .send(ChatDelta {
                            content: "已按短经验材料写入右侧画布，并完成参数体检。".to_owned(),
                            finish_reason: Some("stop".to_owned()),
                            usage: None,
                            tool_calls: Vec::new(),
                        })
                        .await;
                }
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn agent_reads_skill_updates_draft_and_runs_checkup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let skill_dir = dir.path().join("lieflat-gongwen");
        fs::create_dir_all(&skill_dir).expect("mkdir");
        fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: lieflat-gongwen\ndescription: 公文写作 DNA\n---\n# 流程\n先判文体族。\n",
        )
        .expect("write");

        let (registry, _) = SkillRegistry::load_with_roots(Some(dir.path()), None);
        let provider = MockAgentProvider {
            step: AtomicUsize::new(0),
        };
        let agent = WritingAgent::new(&registry, &provider);
        let outcome = agent
            .run_turn(
                AgentTurnInput {
                    user_message: "帮我写一篇社区错时服务短经验材料".to_owned(),
                    history: Vec::new(),
                    document: ODoc::empty(),
                    current_markdown: String::new(),
                    declared_genre: None,
                    references: Vec::new(),
                    reference_folders: Vec::new(),
                    writing_mode: WritingMode::Direct,
                    allow_skill_scripts: false,
                },
                None,
            )
            .await
            .expect("agent turn should succeed");

        assert!(outcome.draft_updated);
        assert_eq!(outcome.title, "关于社区错时服务便民做法的经验材料");
        assert_eq!(outcome.genre.as_deref(), Some("短经验材料"));
        assert_eq!(outcome.tool_traces.len(), 3);
        assert!(outcome.checkup.is_some());
        assert_eq!(outcome.checkup.unwrap().placeholders.len(), 1);
    }

    struct MockLocalRefProvider {
        step: AtomicUsize,
    }

    #[async_trait]
    impl LlmProvider for MockLocalRefProvider {
        fn id(&self) -> &'static str {
            "mock-local-ref"
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                streaming: true,
                json_mode: true,
                tool_calling: true,
                embeddings: false,
                context_window: None,
                is_local: true,
            }
        }

        async fn chat(&self, _request: ChatRequest) -> Result<ChatResponse, LlmError> {
            Err(LlmError::Unsupported)
        }

        async fn chat_stream(
            &self,
            request: ChatRequest,
            sender: Sender<ChatDelta>,
        ) -> Result<(), LlmError> {
            assert!(
                request.tools.iter().any(|t| t.name == "search_local_refs"),
                "search_local_refs should be exposed when reference_folders is non-empty"
            );
            assert!(
                request.tools.iter().any(|t| t.name == "read_local_ref"),
                "read_local_ref should be exposed when reference_folders is non-empty"
            );

            let current = self.step.fetch_add(1, Ordering::SeqCst);
            match current {
                0 => {
                    let _ = sender
                        .send(ChatDelta {
                            content: String::new(),
                            finish_reason: Some("tool_calls".to_owned()),
                            usage: None,
                            tool_calls: vec![ToolCallDelta {
                                index: 0,
                                id: Some("r1".to_owned()),
                                name: Some("search_local_refs".to_owned()),
                                arguments_delta: r#"{"query":"红管家"}"#.to_owned(),
                            }],
                        })
                        .await;
                }
                1 => {
                    let last = request.messages.last().map_or("", |m| m.content.as_str());
                    assert!(
                        last.contains("改造台账.md"),
                        "search_local_refs should return matched file: {last}"
                    );
                    let _ = sender
                        .send(ChatDelta {
                            content: String::new(),
                            finish_reason: Some("tool_calls".to_owned()),
                            usage: None,
                            tool_calls: vec![ToolCallDelta {
                                index: 0,
                                id: Some("r2".to_owned()),
                                name: Some("read_local_ref".to_owned()),
                                arguments_delta: r#"{"folder_index":0,"path":"改造台账.md"}"#
                                    .to_owned(),
                            }],
                        })
                        .await;
                }
                _ => {
                    let last = request.messages.last().map_or("", |m| m.content.as_str());
                    assert!(
                        last.contains("94%"),
                        "read_local_ref should return actual file content: {last}"
                    );
                    let _ = sender
                        .send(ChatDelta {
                            content: "已从本地参考目录查得红管家物业覆盖率 94%。".to_owned(),
                            finish_reason: Some("stop".to_owned()),
                            usage: None,
                            tool_calls: Vec::new(),
                        })
                        .await;
                }
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn agent_searches_and_reads_mounted_local_reference_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("改造台账.md"),
            "# 台账\n2026年全区红管家物业覆盖率达94%。\n",
        )
        .expect("write ref");

        let (registry, _) = SkillRegistry::load_with_roots(None, None);
        let provider = MockLocalRefProvider {
            step: AtomicUsize::new(0),
        };
        let agent = WritingAgent::new(&registry, &provider);
        let outcome = agent
            .run_turn(
                AgentTurnInput {
                    user_message: "查一下本地资料里红管家覆盖率是多少".to_owned(),
                    history: Vec::new(),
                    document: ODoc::empty(),
                    current_markdown: String::new(),
                    declared_genre: None,
                    references: Vec::new(),
                    reference_folders: vec![dir.path().to_path_buf()],
                    writing_mode: WritingMode::Direct,
                    allow_skill_scripts: false,
                },
                None,
            )
            .await
            .expect("turn should succeed");

        assert_eq!(outcome.tool_traces.len(), 2);
        assert!(outcome.tool_traces[0].ok);
        assert!(outcome.tool_traces[1].ok);
        assert!(outcome.assistant_message.contains("94%"));
    }
}
