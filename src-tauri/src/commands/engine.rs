//! Conversational writing agent commands.

use crate::dto::{AgentSendRequest, LoadedConversationPayload};
use crate::error::{IpcError, map_engine_error, map_store_error};
use crate::state::AppState;
use crate::util::{active_skills, lock_documents, provider_client};
use odoc_engine::{
    AgentEvent, AgentTurnInput, AgentTurnOutcome, ConversationMessage, WritingAgent, WritingMode,
};
use odoc_model::{ODoc, apply_markdown, odoc_to_markdown};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;
use tauri::ipc::Channel;

#[tauri::command]
pub(crate) async fn agent_send(
    state: State<'_, AppState>,
    request: AgentSendRequest,
    on_event: Channel<AgentEvent>,
) -> Result<AgentTurnOutcome, IpcError> {
    let user_text = request.message.trim().to_owned();
    if user_text.is_empty() {
        return Err(IpcError::new(
            "invalid_input",
            "请先输入你的写作或修改需求。",
        ));
    }

    let (mut document, history, stored_genre, config) = {
        let mut store = lock_documents(&state)?;
        let config = store.app_config().map_err(map_store_error)?;
        let doc = match store.get_document(&request.document_id) {
            Ok(doc) => doc,
            Err(_) => {
                let mut empty = ODoc::empty();
                if !request.document_id.trim().is_empty() {
                    empty.id.clone_from(&request.document_id);
                }
                store
                    .save_document(&empty, Some("init"))
                    .map_err(map_store_error)?;
                empty
            }
        };
        let (history, stored_genre) =
            match store.load_conversation(&doc.id).map_err(map_store_error)? {
                Some(conv) => {
                    let msgs =
                        serde_json::from_str::<Vec<ConversationMessage>>(&conv.messages_json)
                            .unwrap_or_default();
                    (msgs, conv.declared_genre)
                }
                None => (Vec::new(), None),
            };
        (doc, history, stored_genre, config)
    };

    // Sync any unsaved inline edits from the right-hand editor before the agent inspects the draft.
    let current_markdown = if let Some(md) = request.current_markdown {
        if !md.trim().is_empty() && md.trim() != odoc_to_markdown(&document).trim() {
            apply_markdown(&mut document, None, &md);
        }
        md
    } else {
        odoc_to_markdown(&document)
    };

    let declared_genre = request.declared_genre.or(stored_genre);
    let writing_mode = request.writing_mode.unwrap_or_else(|| {
        if config.writing_mode == "direct" {
            WritingMode::Direct
        } else {
            WritingMode::OutlineFirst
        }
    });

    let provider = provider_client(&state, &request.provider_id)?;
    let skills = active_skills(&state)?;
    let agent = WritingAgent::new(&skills, &provider);

    let reference_folders = config
        .reference_folders
        .iter()
        .map(std::path::PathBuf::from)
        .collect();

    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let turn_input = AgentTurnInput {
        user_message: user_text.clone(),
        history: history.clone(),
        document,
        current_markdown,
        declared_genre,
        references: request.references,
        reference_folders,
        writing_mode,
        allow_skill_scripts: config.allow_skill_scripts,
    };

    let run_future = agent.run_turn(turn_input, Some(tx));
    tokio::pin!(run_future);
    let mut events_open = true;

    let outcome = loop {
        tokio::select! {
            result = &mut run_future => {
                rx.close();
                while let Some(event) = rx.recv().await {
                    let _ = on_event.send(event);
                }
                break result.map_err(map_engine_error)?;
            }
            event = rx.recv(), if events_open => match event {
                Some(event) => {
                    on_event.send(event).map_err(|_| IpcError::new("cancelled", "写作已取消。"))?;
                }
                None => events_open = false,
            }
        }
    };

    // Persist updated document (as a new version when body changed) and conversation history.
    let now = now_millis();
    let mut updated_history = history;
    updated_history.push(ConversationMessage {
        id: format!("msg-{}", uuid::Uuid::new_v4()),
        role: "user".to_owned(),
        content: user_text,
        tool_traces: Vec::new(),
        created_at: now,
    });
    updated_history.push(ConversationMessage {
        id: format!("msg-{}", uuid::Uuid::new_v4()),
        role: "assistant".to_owned(),
        content: outcome.assistant_message.clone(),
        tool_traces: outcome.tool_traces.clone(),
        created_at: now + 1,
    });

    let messages_json = serde_json::to_string(&updated_history)
        .map_err(|_| IpcError::new("serialization_failed", "对话记录无法序列化。"))?;
    {
        let mut store = lock_documents(&state)?;
        if outcome.draft_updated {
            store
                .save_document(&outcome.document, Some("agent_draft"))
                .map_err(map_store_error)?;
        }
        store
            .save_conversation(
                &outcome.document.id,
                outcome.genre.as_deref(),
                &messages_json,
            )
            .map_err(map_store_error)?;
    }

    Ok(outcome)
}

#[tauri::command]
pub(crate) fn load_conversation(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<LoadedConversationPayload, IpcError> {
    let stored = lock_documents(&state)?
        .load_conversation(&document_id)
        .map_err(map_store_error)?;
    match stored {
        Some(conv) => {
            let messages = serde_json::from_str::<Vec<ConversationMessage>>(&conv.messages_json)
                .unwrap_or_default();
            Ok(LoadedConversationPayload {
                document_id: conv.document_id,
                declared_genre: conv.declared_genre,
                messages,
            })
        }
        None => Ok(LoadedConversationPayload {
            document_id,
            declared_genre: None,
            messages: Vec::new(),
        }),
    }
}

#[tauri::command]
pub(crate) fn clear_conversation(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<bool, IpcError> {
    lock_documents(&state)?
        .clear_conversation(&document_id)
        .map_err(map_store_error)
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
