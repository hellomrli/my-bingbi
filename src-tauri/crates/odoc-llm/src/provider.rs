use crate::decoder::{LineDecoder, SseDecoder};
use crate::error::map_reqwest_error;
use crate::{
    Capabilities, ChatDelta, ChatMessage, ChatRequest, ChatResponse, ChatRole, LlmError,
    ProviderKind, ProviderProfile, TokenUsage, ToolCall, ToolCallDelta, ToolDefinition,
};
use async_trait::async_trait;
use futures_util::StreamExt;
use odoc_model::SecurityLevel;
use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use url::Url;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Streaming responses have no whole-request deadline: a long local generation may legitimately
/// run for minutes. Only silence between chunks is treated as a timeout.
const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(120);

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &str;
    fn capabilities(&self) -> Capabilities;

    /// Sends a non-streamed chat request.
    ///
    /// # Errors
    ///
    /// Returns a stable, redacted [`LlmError`] for validation, security, network, HTTP, timeout,
    /// and response parsing failures.
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError>;

    /// Streams chat deltas into `sender` until the provider reports completion.
    ///
    /// Closing the receiving side cancels an in-flight response at the next network yield.
    ///
    /// # Errors
    ///
    /// Returns a stable, redacted [`LlmError`] for validation, security, cancellation, network,
    /// HTTP, timeout, and stream parsing failures.
    async fn chat_stream(
        &self,
        request: ChatRequest,
        sender: Sender<ChatDelta>,
    ) -> Result<(), LlmError>;

    /// Embeds texts into vectors for semantic retrieval, when the provider supports it.
    ///
    /// # Errors
    ///
    /// Returns a stable, redacted [`LlmError`] or [`LlmError::Unsupported`].
    async fn embed(
        &self,
        _texts: &[String],
        _security_level: SecurityLevel,
    ) -> Result<Vec<Vec<f32>>, LlmError> {
        Err(LlmError::Unsupported)
    }

    /// Lists the model identifiers the upstream service currently exposes.
    ///
    /// # Errors
    ///
    /// Returns a stable, redacted [`LlmError`].
    async fn list_models(&self) -> Result<Vec<String>, LlmError> {
        Ok(Vec::new())
    }
}

pub struct ProviderClient {
    profile: ProviderProfile,
    client: Client,
    stream_client: Client,
    stream_header_timeout: Duration,
    api_key: Option<String>,
}

impl ProviderClient {
    /// Creates a client from validated, non-sensitive provider metadata and an optional secret.
    ///
    /// # Errors
    ///
    /// Returns [`LlmError::InvalidConfiguration`] for invalid metadata or an HTTP client that
    /// cannot be constructed.
    pub fn new(profile: ProviderProfile, api_key: Option<String>) -> Result<Self, LlmError> {
        Self::with_timeout(profile, api_key, DEFAULT_REQUEST_TIMEOUT)
    }

    /// Creates a provider with a custom whole-request timeout.
    ///
    /// # Errors
    ///
    /// Returns [`LlmError::InvalidConfiguration`] for invalid metadata, a zero timeout, or an HTTP
    /// client that cannot be constructed.
    pub fn with_timeout(
        profile: ProviderProfile,
        api_key: Option<String>,
        timeout: Duration,
    ) -> Result<Self, LlmError> {
        profile.validate()?;
        if timeout.is_zero() || api_key.as_ref().is_some_and(String::is_empty) {
            return Err(LlmError::InvalidConfiguration);
        }
        let client = Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT.min(timeout))
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("bingbi/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| LlmError::InvalidConfiguration)?;
        let stream_client = Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT.min(timeout))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("bingbi/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| LlmError::InvalidConfiguration)?;
        Ok(Self {
            profile,
            client,
            stream_client,
            stream_header_timeout: timeout,
            api_key,
        })
    }

    pub fn profile(&self) -> &ProviderProfile {
        &self.profile
    }

    fn validate_request(&self, request: &ChatRequest) -> Result<(), LlmError> {
        self.profile.validate()?;
        if !self.profile.enabled {
            return Err(LlmError::ProviderDisabled);
        }
        if !request.security_level.allows_remote_provider() && !self.profile.is_local {
            return Err(LlmError::RemoteProviderBlocked);
        }
        request.validate()
    }

    fn chat_endpoint(&self) -> Result<Url, LlmError> {
        let base = self.api_base()?;
        let endpoint = match self.profile.kind {
            ProviderKind::OpenAiCompatible => "chat/completions",
            ProviderKind::Anthropic => "messages",
            ProviderKind::Ollama => "chat",
        };
        base.join(endpoint)
            .map_err(|_| LlmError::InvalidConfiguration)
    }

    fn models_endpoint(&self) -> Result<Url, LlmError> {
        let base = self.api_base()?;
        let endpoint = match self.profile.kind {
            ProviderKind::OpenAiCompatible | ProviderKind::Anthropic => "models",
            ProviderKind::Ollama => "tags",
        };
        base.join(endpoint)
            .map_err(|_| LlmError::InvalidConfiguration)
    }

    fn embeddings_endpoint(&self) -> Result<Url, LlmError> {
        let base = self.api_base()?;
        base.join("embeddings")
            .map_err(|_| LlmError::InvalidConfiguration)
    }

    fn api_base(&self) -> Result<Url, LlmError> {
        let mut base = self.base_url()?;
        if base.path().trim_matches('/').is_empty() {
            let default_root = match self.profile.kind {
                ProviderKind::OpenAiCompatible | ProviderKind::Anthropic => "v1/",
                ProviderKind::Ollama => "api/",
            };
            base.set_path(&format!("/{default_root}"));
        }
        Ok(base)
    }

    fn base_url(&self) -> Result<Url, LlmError> {
        Url::parse(&format!("{}/", self.profile.base_url.trim_end_matches('/')))
            .map_err(|_| LlmError::InvalidConfiguration)
    }

    fn authorize(&self, mut builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.profile.kind == ProviderKind::Anthropic {
            if let Some(api_key) = self.api_key.as_deref() {
                builder = builder.header("x-api-key", api_key);
            }
            builder.header("anthropic-version", "2023-06-01")
        } else {
            if let Some(api_key) = self.api_key.as_deref() {
                builder = builder.bearer_auth(api_key);
            }
            builder
        }
    }

    fn post(&self, body: &impl Serialize) -> Result<reqwest::RequestBuilder, LlmError> {
        Ok(self.authorize(self.client.post(self.chat_endpoint()?).json(body)))
    }

    fn post_stream(&self, body: &impl Serialize) -> Result<reqwest::RequestBuilder, LlmError> {
        Ok(self.authorize(self.stream_client.post(self.chat_endpoint()?).json(body)))
    }

    async fn send(&self, body: &impl Serialize) -> Result<Response, LlmError> {
        let response = self
            .post(body)?
            .send()
            .await
            .map_err(|error| map_reqwest_error(&error))?;
        ensure_success(response)
    }

    async fn send_streaming(&self, body: &impl Serialize) -> Result<Response, LlmError> {
        let response =
            tokio::time::timeout(self.stream_header_timeout, self.post_stream(body)?.send())
                .await
                .map_err(|_| LlmError::Timeout)?
                .map_err(|error| map_reqwest_error(&error))?;
        ensure_success(response)
    }

    async fn send_models(&self) -> Result<Response, LlmError> {
        let response = self
            .authorize(self.client.get(self.models_endpoint()?))
            .send()
            .await
            .map_err(|error| map_reqwest_error(&error))?;
        ensure_success(response)
    }

    async fn chat_openai(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        let body = OpenAiRequest::new(&self.profile.model, request, false);
        let response = self.send(&body).await?;
        let response: OpenAiResponse = decode_json(response).await?;
        let choice = response
            .choices
            .into_iter()
            .next()
            .ok_or(LlmError::InvalidResponse)?;
        let tool_calls = choice
            .message
            .tool_calls
            .into_iter()
            .map(OpenAiToolCall::into_tool_call)
            .collect();
        Ok(ChatResponse {
            content: choice.message.content.unwrap_or_default(),
            finish_reason: choice.finish_reason,
            usage: response.usage.map(OpenAiUsage::into_usage),
            tool_calls,
        })
    }

    async fn stream_openai(
        &self,
        request: ChatRequest,
        sender: Sender<ChatDelta>,
    ) -> Result<(), LlmError> {
        let body = OpenAiRequest::new(&self.profile.model, request, true);
        let response = self.send_streaming(&body).await?;
        let mut stream = response.bytes_stream();
        let mut decoder = SseDecoder::default();
        let mut terminal = false;

        loop {
            tokio::select! {
                () = sender.closed() => return Err(LlmError::Cancelled),
                next = tokio::time::timeout(STREAM_IDLE_TIMEOUT, stream.next()) => match next {
                    Ok(Some(Ok(chunk))) => {
                        for event in decoder.push(&chunk)? {
                            if process_openai_event(&event, &sender).await? {
                                return Ok(());
                            }
                            terminal |= openai_event_is_terminal(&event)?;
                        }
                    }
                    Ok(Some(Err(error))) => return Err(map_reqwest_error(&error)),
                    Ok(None) => break,
                    Err(_elapsed) => return Err(LlmError::Timeout),
                }
            }
        }
        for event in decoder.finish()? {
            if process_openai_event(&event, &sender).await? {
                return Ok(());
            }
            terminal |= openai_event_is_terminal(&event)?;
        }
        if terminal {
            Ok(())
        } else {
            Err(LlmError::InvalidResponse)
        }
    }

    async fn chat_ollama(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        let body = OllamaRequest::new(&self.profile.model, request, false);
        let response = self.send(&body).await?;
        let response: OllamaResponse = response
            .json()
            .await
            .map_err(|_| LlmError::InvalidResponse)?;
        if !response.done {
            return Err(LlmError::InvalidResponse);
        }
        Ok(response.into_chat_response())
    }

    async fn stream_ollama(
        &self,
        request: ChatRequest,
        sender: Sender<ChatDelta>,
    ) -> Result<(), LlmError> {
        let body = OllamaRequest::new(&self.profile.model, request, true);
        let response = self.send_streaming(&body).await?;
        let mut stream = response.bytes_stream();
        let mut decoder = LineDecoder::default();

        loop {
            tokio::select! {
                () = sender.closed() => return Err(LlmError::Cancelled),
                next = tokio::time::timeout(STREAM_IDLE_TIMEOUT, stream.next()) => match next {
                    Ok(Some(Ok(chunk))) => {
                        for line in decoder.push(&chunk)? {
                            if process_ollama_line(&line, &sender).await? {
                                return Ok(());
                            }
                        }
                    }
                    Ok(Some(Err(error))) => return Err(map_reqwest_error(&error)),
                    Ok(None) => break,
                    Err(_elapsed) => return Err(LlmError::Timeout),
                }
            }
        }
        for line in decoder.finish()? {
            if process_ollama_line(&line, &sender).await? {
                return Ok(());
            }
        }
        Err(LlmError::InvalidResponse)
    }

    async fn chat_anthropic(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        let body = AnthropicRequest::new(&self.profile.model, request, false);
        let response = self.send(&body).await?;
        let response: AnthropicResponse = response
            .json()
            .await
            .map_err(|_| LlmError::InvalidResponse)?;
        Ok(response.into_chat_response())
    }

    async fn stream_anthropic(
        &self,
        request: ChatRequest,
        sender: Sender<ChatDelta>,
    ) -> Result<(), LlmError> {
        let body = AnthropicRequest::new(&self.profile.model, request, true);
        let response = self.send_streaming(&body).await?;
        let mut stream = response.bytes_stream();
        let mut decoder = SseDecoder::default();
        let mut terminal = false;
        let mut prompt_tokens = None;

        loop {
            tokio::select! {
                () = sender.closed() => return Err(LlmError::Cancelled),
                next = tokio::time::timeout(STREAM_IDLE_TIMEOUT, stream.next()) => match next {
                    Ok(Some(Ok(chunk))) => {
                        for event in decoder.push(&chunk)? {
                            if process_anthropic_event(&event, &mut prompt_tokens, &sender).await? {
                                return Ok(());
                            }
                            terminal |= anthropic_event_is_terminal(&event)?;
                        }
                    }
                    Ok(Some(Err(error))) => return Err(map_reqwest_error(&error)),
                    Ok(None) => break,
                    Err(_elapsed) => return Err(LlmError::Timeout),
                }
            }
        }
        for event in decoder.finish()? {
            if process_anthropic_event(&event, &mut prompt_tokens, &sender).await? {
                return Ok(());
            }
            terminal |= anthropic_event_is_terminal(&event)?;
        }
        if terminal {
            Ok(())
        } else {
            Err(LlmError::InvalidResponse)
        }
    }

    async fn list_models_impl(&self) -> Result<Vec<String>, LlmError> {
        self.validate_profile()?;
        let response = self.send_models().await?;
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|_| LlmError::InvalidResponse)?;
        let body = unwrap_success_envelope(body);
        let entries = match self.profile.kind {
            ProviderKind::Ollama => body.get("models").and_then(serde_json::Value::as_array),
            ProviderKind::OpenAiCompatible | ProviderKind::Anthropic => {
                body.get("data").and_then(serde_json::Value::as_array)
            }
        };
        let Some(entries) = entries else {
            return Err(LlmError::InvalidResponse);
        };
        let mut models = Vec::new();
        for entry in entries {
            let key = if self.profile.kind == ProviderKind::Ollama {
                "name"
            } else {
                "id"
            };
            if let Some(name) = entry.get(key).and_then(serde_json::Value::as_str)
                && !name.is_empty()
                && !models.iter().any(|model: &String| model == name)
            {
                models.push(name.to_owned());
            }
        }
        models.sort();
        Ok(models)
    }

    fn validate_profile(&self) -> Result<(), LlmError> {
        if !self.profile.enabled {
            return Err(LlmError::ProviderDisabled);
        }
        Ok(())
    }
}

#[async_trait]
impl LlmProvider for ProviderClient {
    fn id(&self) -> &str {
        &self.profile.id
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            streaming: true,
            json_mode: true,
            tool_calling: true,
            embeddings: self.profile.kind == ProviderKind::OpenAiCompatible,
            context_window: None,
            is_local: self.profile.is_local,
        }
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LlmError> {
        self.validate_request(&request)?;
        match self.profile.kind {
            ProviderKind::OpenAiCompatible => self.chat_openai(request).await,
            ProviderKind::Anthropic => self.chat_anthropic(request).await,
            ProviderKind::Ollama => self.chat_ollama(request).await,
        }
    }

    async fn chat_stream(
        &self,
        request: ChatRequest,
        sender: Sender<ChatDelta>,
    ) -> Result<(), LlmError> {
        self.validate_request(&request)?;
        if sender.is_closed() {
            return Err(LlmError::Cancelled);
        }
        match self.profile.kind {
            ProviderKind::OpenAiCompatible => self.stream_openai(request, sender).await,
            ProviderKind::Anthropic => self.stream_anthropic(request, sender).await,
            ProviderKind::Ollama => self.stream_ollama(request, sender).await,
        }
    }

    async fn embed(
        &self,
        texts: &[String],
        security_level: SecurityLevel,
    ) -> Result<Vec<Vec<f32>>, LlmError> {
        if texts.is_empty() || texts.iter().any(String::is_empty) {
            return Err(LlmError::InvalidRequest);
        }
        self.profile.validate()?;
        if !self.profile.enabled {
            return Err(LlmError::ProviderDisabled);
        }
        if !security_level.allows_remote_provider() && !self.profile.is_local {
            return Err(LlmError::RemoteProviderBlocked);
        }
        if self.profile.kind != ProviderKind::OpenAiCompatible {
            return Err(LlmError::Unsupported);
        }
        let body = EmbeddingRequest {
            model: &self.profile.model,
            input: texts,
        };
        let response = self
            .authorize(self.client.post(self.embeddings_endpoint()?).json(&body))
            .send()
            .await
            .map_err(|error| map_reqwest_error(&error))?;
        let response: EmbeddingResponse = decode_json(ensure_success(response)?).await?;
        let vectors = response
            .data
            .into_iter()
            .map(|entry| entry.embedding)
            .collect::<Vec<_>>();
        if vectors.len() != texts.len() {
            return Err(LlmError::InvalidResponse);
        }
        Ok(vectors)
    }

    async fn list_models(&self) -> Result<Vec<String>, LlmError> {
        self.list_models_impl().await
    }
}

fn ensure_success(response: Response) -> Result<Response, LlmError> {
    let status = response.status();
    if status.is_success() {
        Ok(response)
    } else {
        Err(LlmError::HttpStatus(status.as_u16()))
    }
}

async fn decode_json<T: serde::de::DeserializeOwned>(response: Response) -> Result<T, LlmError> {
    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|_| LlmError::InvalidResponse)?;
    serde_json::from_value(unwrap_success_envelope(value)).map_err(|_| LlmError::InvalidResponse)
}

fn unwrap_success_envelope(value: serde_json::Value) -> serde_json::Value {
    if value.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
        return value;
    }
    match value.get("data") {
        Some(data) if !data.is_null() => data.clone(),
        _ => value,
    }
}

async fn send_delta(sender: &Sender<ChatDelta>, delta: ChatDelta) -> Result<(), LlmError> {
    if delta.content.is_empty()
        && delta.finish_reason.is_none()
        && delta.usage.is_none()
        && delta.tool_calls.is_empty()
    {
        return Ok(());
    }
    sender.send(delta).await.map_err(|_| LlmError::Cancelled)
}

async fn process_openai_event(event: &str, sender: &Sender<ChatDelta>) -> Result<bool, LlmError> {
    if event.trim() == "[DONE]" {
        return Ok(true);
    }
    let chunk: OpenAiChunk = serde_json::from_str(event).map_err(|_| LlmError::InvalidResponse)?;
    let choice = chunk.choices.into_iter().next();
    let tool_calls = choice
        .as_ref()
        .map(|choice| {
            choice
                .delta
                .tool_calls
                .iter()
                .map(|call| ToolCallDelta {
                    index: call.index,
                    id: call.id.clone(),
                    name: call.function.as_ref().and_then(|f| f.name.clone()),
                    arguments_delta: call
                        .function
                        .as_ref()
                        .and_then(|f| f.arguments.clone())
                        .unwrap_or_default(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let delta = ChatDelta {
        content: choice
            .as_ref()
            .and_then(|choice| choice.delta.content.clone())
            .unwrap_or_default(),
        finish_reason: choice.and_then(|choice| choice.finish_reason),
        usage: chunk.usage.map(OpenAiUsage::into_usage),
        tool_calls,
    };
    send_delta(sender, delta).await?;
    Ok(false)
}

fn openai_event_is_terminal(event: &str) -> Result<bool, LlmError> {
    if event.trim() == "[DONE]" {
        return Ok(true);
    }
    let chunk: OpenAiChunk = serde_json::from_str(event).map_err(|_| LlmError::InvalidResponse)?;
    Ok(chunk
        .choices
        .iter()
        .any(|choice| choice.finish_reason.is_some()))
}

async fn process_ollama_line(line: &str, sender: &Sender<ChatDelta>) -> Result<bool, LlmError> {
    let response: OllamaResponse =
        serde_json::from_str(line).map_err(|_| LlmError::InvalidResponse)?;
    let done = response.done;
    send_delta(sender, response.into_delta()).await?;
    Ok(done)
}

// ── Shared / OpenAI wire types ──

#[derive(Serialize)]
struct EmbeddingRequest<'a> {
    model: &'a str,
    input: &'a [String],
}

#[derive(Deserialize)]
struct EmbeddingResponse {
    data: Vec<EmbeddingEntry>,
}

#[derive(Deserialize)]
struct EmbeddingEntry {
    embedding: Vec<f32>,
}

#[derive(Serialize)]
struct OpenAiTool {
    #[serde(rename = "type")]
    kind: &'static str,
    function: OpenAiToolFunction,
}

#[derive(Serialize)]
struct OpenAiToolFunction {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

impl From<ToolDefinition> for OpenAiTool {
    fn from(def: ToolDefinition) -> Self {
        Self {
            kind: "function",
            function: OpenAiToolFunction {
                name: def.name,
                description: def.description,
                parameters: def.parameters,
            },
        }
    }
}

#[derive(Serialize)]
struct OpenAiWireMessage {
    role: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OpenAiWireToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
}

#[derive(Serialize)]
struct OpenAiWireToolCall {
    id: String,
    #[serde(rename = "type")]
    kind: &'static str,
    function: OpenAiWireFunctionCall,
}

#[derive(Serialize)]
struct OpenAiWireFunctionCall {
    name: String,
    arguments: String,
}

impl From<ChatMessage> for OpenAiWireMessage {
    fn from(message: ChatMessage) -> Self {
        match message.role {
            ChatRole::System => Self {
                role: "system",
                content: Some(message.content),
                tool_calls: None,
                tool_call_id: None,
            },
            ChatRole::User => Self {
                role: "user",
                content: Some(message.content),
                tool_calls: None,
                tool_call_id: None,
            },
            ChatRole::Assistant => {
                let has_tools = !message.tool_calls.is_empty();
                let content = if has_tools && message.content.is_empty() {
                    None
                } else {
                    Some(message.content)
                };
                let tool_calls = has_tools.then(|| {
                    message
                        .tool_calls
                        .into_iter()
                        .map(|call| OpenAiWireToolCall {
                            id: call.id,
                            kind: "function",
                            function: OpenAiWireFunctionCall {
                                name: call.name,
                                arguments: call.arguments,
                            },
                        })
                        .collect()
                });
                Self {
                    role: "assistant",
                    content,
                    tool_calls,
                    tool_call_id: None,
                }
            }
            ChatRole::Tool => Self {
                role: "tool",
                content: Some(message.content),
                tool_calls: None,
                tool_call_id: message.tool_call_id,
            },
        }
    }
}

#[derive(Serialize)]
struct OpenAiRequest<'a> {
    model: &'a str,
    messages: Vec<OpenAiWireMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<OpenAiTool>>,
}

impl<'a> OpenAiRequest<'a> {
    fn new(model: &'a str, request: ChatRequest, stream: bool) -> Self {
        let tools = (!request.tools.is_empty())
            .then(|| request.tools.into_iter().map(OpenAiTool::from).collect());
        Self {
            model,
            messages: request
                .messages
                .into_iter()
                .map(OpenAiWireMessage::from)
                .collect(),
            stream,
            stream_options: stream.then_some(StreamOptions {
                include_usage: true,
            }),
            temperature: request.temperature,
            max_tokens: request.max_tokens,
            response_format: request.json_mode.then_some(ResponseFormat {
                kind: "json_object",
            }),
            tools,
        }
    }
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

#[derive(Serialize)]
struct ResponseFormat {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Deserialize)]
struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiMessage {
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<OpenAiToolCall>,
}

#[derive(Deserialize)]
struct OpenAiToolCall {
    id: String,
    function: OpenAiFunctionCall,
}

#[derive(Deserialize)]
struct OpenAiFunctionCall {
    name: String,
    arguments: String,
}

impl OpenAiToolCall {
    fn into_tool_call(self) -> ToolCall {
        ToolCall {
            id: self.id,
            name: self.function.name,
            arguments: self.function.arguments,
        }
    }
}

#[derive(Deserialize)]
struct OpenAiChunk {
    #[serde(default)]
    choices: Vec<OpenAiChunkChoice>,
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct OpenAiUsage {
    #[serde(rename = "prompt_tokens")]
    prompt: u32,
    #[serde(rename = "completion_tokens")]
    completion: u32,
    #[serde(rename = "total_tokens")]
    total: u32,
}

impl OpenAiUsage {
    const fn into_usage(self) -> TokenUsage {
        TokenUsage {
            prompt_tokens: self.prompt,
            completion_tokens: self.completion,
            total_tokens: self.total,
        }
    }
}

#[derive(Deserialize)]
struct OpenAiChunkChoice {
    delta: OpenAiChunkDelta,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiChunkDelta {
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<OpenAiChunkToolCall>,
}

#[derive(Deserialize)]
struct OpenAiChunkToolCall {
    #[serde(default)]
    index: usize,
    id: Option<String>,
    function: Option<OpenAiChunkFunction>,
}

#[derive(Deserialize)]
struct OpenAiChunkFunction {
    name: Option<String>,
    arguments: Option<String>,
}

// ── Ollama wire types ──

#[derive(Serialize)]
struct OllamaWireMessage {
    role: &'static str,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OllamaWireToolCall>>,
}

#[derive(Serialize)]
struct OllamaWireToolCall {
    function: OllamaWireFunction,
}

#[derive(Serialize)]
struct OllamaWireFunction {
    name: String,
    arguments: serde_json::Value,
}

impl From<ChatMessage> for OllamaWireMessage {
    fn from(message: ChatMessage) -> Self {
        let role = match message.role {
            ChatRole::System => "system",
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
            ChatRole::Tool => "tool",
        };
        let tool_calls = (!message.tool_calls.is_empty()).then(|| {
            message
                .tool_calls
                .into_iter()
                .map(|call| OllamaWireToolCall {
                    function: OllamaWireFunction {
                        name: call.name,
                        arguments: serde_json::from_str(&call.arguments)
                            .unwrap_or_else(|_| serde_json::json!({})),
                    },
                })
                .collect()
        });
        Self {
            role,
            content: message.content,
            tool_calls,
        }
    }
}

#[derive(Serialize)]
struct OllamaRequest<'a> {
    model: &'a str,
    messages: Vec<OllamaWireMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'static str>,
    #[serde(skip_serializing_if = "OllamaOptions::is_empty")]
    options: OllamaOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<OpenAiTool>>,
}

impl<'a> OllamaRequest<'a> {
    fn new(model: &'a str, request: ChatRequest, stream: bool) -> Self {
        let tools = (!request.tools.is_empty())
            .then(|| request.tools.into_iter().map(OpenAiTool::from).collect());
        Self {
            model,
            messages: request
                .messages
                .into_iter()
                .map(OllamaWireMessage::from)
                .collect(),
            stream,
            format: request.json_mode.then_some("json"),
            options: OllamaOptions {
                temperature: request.temperature,
                num_predict: request.max_tokens,
            },
            tools,
        }
    }
}

#[derive(Serialize)]
struct OllamaOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    num_predict: Option<u32>,
}

impl OllamaOptions {
    const fn is_empty(&self) -> bool {
        self.temperature.is_none() && self.num_predict.is_none()
    }
}

#[derive(Deserialize)]
struct OllamaResponse {
    message: OllamaMessage,
    #[serde(default)]
    done: bool,
    done_reason: Option<String>,
    prompt_eval_count: Option<u32>,
    eval_count: Option<u32>,
}

impl OllamaResponse {
    fn into_chat_response(self) -> ChatResponse {
        let usage = self.usage();
        let tool_calls = self
            .message
            .tool_calls
            .into_iter()
            .enumerate()
            .map(|(index, call)| ToolCall {
                id: call.id.unwrap_or_else(|| format!("ollama_call_{index}")),
                name: call.function.name,
                arguments: serde_json::to_string(&call.function.arguments)
                    .unwrap_or_else(|_| "{}".to_owned()),
            })
            .collect();
        ChatResponse {
            content: self.message.content,
            finish_reason: self.done_reason,
            usage,
            tool_calls,
        }
    }

    fn into_delta(self) -> ChatDelta {
        let usage = self.usage();
        let tool_calls = self
            .message
            .tool_calls
            .into_iter()
            .enumerate()
            .map(|(index, call)| ToolCallDelta {
                index,
                id: Some(call.id.unwrap_or_else(|| format!("ollama_call_{index}"))),
                name: Some(call.function.name),
                arguments_delta: serde_json::to_string(&call.function.arguments)
                    .unwrap_or_else(|_| "{}".to_owned()),
            })
            .collect();
        ChatDelta {
            content: self.message.content,
            finish_reason: self.done_reason,
            usage,
            tool_calls,
        }
    }

    fn usage(&self) -> Option<TokenUsage> {
        match (self.prompt_eval_count, self.eval_count) {
            (None, None) => None,
            (prompt, completion) => {
                let prompt_tokens = prompt.unwrap_or_default();
                let completion_tokens = completion.unwrap_or_default();
                Some(TokenUsage {
                    prompt_tokens,
                    completion_tokens,
                    total_tokens: prompt_tokens.saturating_add(completion_tokens),
                })
            }
        }
    }
}

#[derive(Deserialize)]
struct OllamaMessage {
    #[serde(default)]
    content: String,
    #[serde(default)]
    tool_calls: Vec<OllamaIncomingToolCall>,
}

#[derive(Deserialize)]
struct OllamaIncomingToolCall {
    id: Option<String>,
    function: OllamaIncomingFunction,
}

#[derive(Deserialize)]
struct OllamaIncomingFunction {
    name: String,
    #[serde(default)]
    arguments: serde_json::Value,
}

// ── Anthropic wire types ──

const ANTHROPIC_JSON_MODE_NOTE: &str = "\n只输出合法的 JSON，不要输出任何解释、前缀或前后缀文本。";

#[derive(Serialize)]
struct AnthropicTool {
    name: String,
    description: String,
    input_schema: serde_json::Value,
}

impl From<ToolDefinition> for AnthropicTool {
    fn from(def: ToolDefinition) -> Self {
        Self {
            name: def.name,
            description: def.description,
            input_schema: def.parameters,
        }
    }
}

#[derive(Serialize)]
struct AnthropicRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<AnthropicMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<AnthropicTool>>,
}

impl<'a> AnthropicRequest<'a> {
    fn new(model: &'a str, request: ChatRequest, stream: bool) -> Self {
        let mut system = request
            .messages
            .iter()
            .filter(|message| message.role == ChatRole::System)
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        if request.json_mode {
            system.push_str(ANTHROPIC_JSON_MODE_NOTE);
        }
        let mut messages: Vec<AnthropicMessage> = Vec::new();
        let mut pending_tool_results: Vec<serde_json::Value> = Vec::new();

        let flush_tools = |messages: &mut Vec<AnthropicMessage>,
                           pending: &mut Vec<serde_json::Value>| {
            if !pending.is_empty() {
                messages.push(AnthropicMessage {
                    role: "user",
                    content: serde_json::Value::Array(std::mem::take(pending)),
                });
            }
        };

        for message in request.messages {
            match message.role {
                ChatRole::System => {}
                ChatRole::Tool => {
                    pending_tool_results.push(serde_json::json!({
                        "type": "tool_result",
                        "tool_use_id": message.tool_call_id.unwrap_or_default(),
                        "content": message.content,
                    }));
                }
                ChatRole::User => {
                    flush_tools(&mut messages, &mut pending_tool_results);
                    messages.push(AnthropicMessage {
                        role: "user",
                        content: serde_json::Value::String(message.content),
                    });
                }
                ChatRole::Assistant => {
                    flush_tools(&mut messages, &mut pending_tool_results);
                    if message.tool_calls.is_empty() {
                        messages.push(AnthropicMessage {
                            role: "assistant",
                            content: serde_json::Value::String(message.content),
                        });
                    } else {
                        let mut blocks = Vec::new();
                        if !message.content.is_empty() {
                            blocks.push(serde_json::json!({
                                "type": "text",
                                "text": message.content,
                            }));
                        }
                        for call in message.tool_calls {
                            let input: serde_json::Value = serde_json::from_str(&call.arguments)
                                .unwrap_or_else(|_| serde_json::json!({}));
                            blocks.push(serde_json::json!({
                                "type": "tool_use",
                                "id": call.id,
                                "name": call.name,
                                "input": input,
                            }));
                        }
                        messages.push(AnthropicMessage {
                            role: "assistant",
                            content: serde_json::Value::Array(blocks),
                        });
                    }
                }
            }
        }
        flush_tools(&mut messages, &mut pending_tool_results);

        let tools = (!request.tools.is_empty())
            .then(|| request.tools.into_iter().map(AnthropicTool::from).collect());
        Self {
            model,
            max_tokens: request.max_tokens.unwrap_or(8192),
            system: (!system.is_empty()).then_some(system),
            messages,
            stream,
            tools,
        }
    }
}

#[derive(Serialize)]
struct AnthropicMessage {
    role: &'static str,
    content: serde_json::Value,
}

#[derive(Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicContentBlock>,
    stop_reason: Option<String>,
    usage: Option<AnthropicUsage>,
}

impl AnthropicResponse {
    fn into_chat_response(self) -> ChatResponse {
        let mut text = String::new();
        let mut tool_calls = Vec::new();
        for block in self.content {
            match block.kind.as_str() {
                "text" => {
                    if let Some(chunk) = block.text {
                        text.push_str(&chunk);
                    }
                }
                "tool_use" => {
                    if let (Some(id), Some(name)) = (block.id, block.name) {
                        let arguments = serde_json::to_string(
                            &block.input.unwrap_or_else(|| serde_json::json!({})),
                        )
                        .unwrap_or_else(|_| "{}".to_owned());
                        tool_calls.push(ToolCall {
                            id,
                            name,
                            arguments,
                        });
                    }
                }
                _ => {}
            }
        }
        ChatResponse {
            content: text,
            finish_reason: self.stop_reason,
            usage: self.usage.map(AnthropicUsage::into_usage),
            tool_calls,
        }
    }
}

#[derive(Deserialize)]
struct AnthropicContentBlock {
    #[serde(rename = "type", default)]
    kind: String,
    text: Option<String>,
    id: Option<String>,
    name: Option<String>,
    input: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct AnthropicUsage {
    #[serde(default, rename = "input_tokens")]
    input: u32,
    #[serde(default, rename = "output_tokens")]
    output: u32,
}

impl AnthropicUsage {
    const fn into_usage(self) -> TokenUsage {
        TokenUsage {
            prompt_tokens: self.input,
            completion_tokens: self.output,
            total_tokens: self.input.saturating_add(self.output),
        }
    }
}

#[derive(Deserialize)]
struct AnthropicStreamEvent {
    #[serde(rename = "type")]
    kind: String,
    index: Option<usize>,
    content_block: Option<AnthropicContentBlock>,
    delta: Option<AnthropicStreamDelta>,
    message: Option<AnthropicStartMessage>,
    usage: Option<AnthropicUsage>,
}

#[derive(Deserialize)]
struct AnthropicStartMessage {
    usage: Option<AnthropicUsage>,
}

#[derive(Deserialize)]
struct AnthropicStreamDelta {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
    partial_json: Option<String>,
    stop_reason: Option<String>,
}

fn anthropic_event_is_terminal(event: &str) -> Result<bool, LlmError> {
    let event: AnthropicStreamEvent =
        serde_json::from_str(event).map_err(|_| LlmError::InvalidResponse)?;
    Ok(event.kind == "message_stop")
}

async fn process_anthropic_event(
    event: &str,
    prompt_tokens: &mut Option<u32>,
    sender: &Sender<ChatDelta>,
) -> Result<bool, LlmError> {
    let event: AnthropicStreamEvent =
        serde_json::from_str(event).map_err(|_| LlmError::InvalidResponse)?;
    let delta = match event.kind.as_str() {
        "message_stop" => return Ok(true),
        "message_start" => {
            let input = event
                .message
                .and_then(|message| message.usage)
                .map(|usage| usage.input);
            if input.is_some() {
                *prompt_tokens = input;
            }
            return Ok(false);
        }
        "content_block_start" => {
            if let Some(block) = event.content_block
                && block.kind == "tool_use"
            {
                ChatDelta {
                    content: String::new(),
                    finish_reason: None,
                    usage: None,
                    tool_calls: vec![ToolCallDelta {
                        index: event.index.unwrap_or(0),
                        id: block.id,
                        name: block.name,
                        arguments_delta: String::new(),
                    }],
                }
            } else {
                return Ok(false);
            }
        }
        "content_block_delta" => {
            let Some(delta) = event.delta else {
                return Ok(false);
            };
            match delta.kind.as_deref() {
                Some("text_delta") => ChatDelta {
                    content: delta.text.unwrap_or_default(),
                    finish_reason: None,
                    usage: None,
                    tool_calls: Vec::new(),
                },
                Some("input_json_delta") => ChatDelta {
                    content: String::new(),
                    finish_reason: None,
                    usage: None,
                    tool_calls: vec![ToolCallDelta {
                        index: event.index.unwrap_or(0),
                        id: None,
                        name: None,
                        arguments_delta: delta.partial_json.unwrap_or_default(),
                    }],
                },
                _ => return Ok(false),
            }
        }
        "message_delta" => {
            let prompt = prompt_tokens.unwrap_or_default();
            ChatDelta {
                content: String::new(),
                finish_reason: event
                    .delta
                    .as_ref()
                    .and_then(|delta| delta.stop_reason.clone()),
                usage: event.usage.map(|usage| TokenUsage {
                    prompt_tokens: prompt,
                    completion_tokens: usage.output,
                    total_tokens: prompt.saturating_add(usage.output),
                }),
                tool_calls: Vec::new(),
            }
        }
        _ => return Ok(false),
    };
    send_delta(sender, delta).await?;
    Ok(false)
}
