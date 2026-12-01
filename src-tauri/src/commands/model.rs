//! Provider connectivity and model listing commands.

use crate::error::{IpcError, map_llm_error};
use crate::state::AppState;
use crate::util::provider_client;
use odoc_llm::{ChatMessage, ChatRequest, ConnectionTestResult, LlmProvider};
use odoc_model::SecurityLevel;
use std::time::Instant;
use tauri::State;

#[tauri::command]
pub(crate) async fn test_provider_connection(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<ConnectionTestResult, IpcError> {
    let client = provider_client(&state, &provider_id)?;
    let model = client.profile().model.clone();
    let capabilities = client.capabilities();
    let started = Instant::now();
    client
        .chat(connection_test_request())
        .await
        .map_err(map_llm_error)?;
    Ok(ConnectionTestResult {
        provider_id,
        model,
        latency_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        capabilities,
    })
}

#[tauri::command]
pub(crate) async fn list_provider_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<String>, IpcError> {
    provider_client(&state, &provider_id)?
        .list_models()
        .await
        .map_err(map_llm_error)
}

fn connection_test_request() -> ChatRequest {
    ChatRequest {
        messages: vec![ChatMessage::user("只回复 OK")],
        temperature: Some(0.0),
        max_tokens: Some(64),
        json_mode: false,
        security_level: SecurityLevel::Internal,
        tools: Vec::new(),
    }
}
