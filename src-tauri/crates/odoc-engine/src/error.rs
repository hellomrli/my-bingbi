use odoc_llm::LlmError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("input message or document is invalid")]
    InvalidInput,
    #[error("writing turn was cancelled")]
    Cancelled,
    #[error("agent exceeded maximum tool steps")]
    MaxStepsExceeded,
    #[error("model error: {0}")]
    Llm(#[from] LlmError),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl EngineError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::Cancelled => "cancelled",
            Self::MaxStepsExceeded => "agent_max_steps",
            Self::Llm(error) => error.code(),
            Self::Serialization(_) => "serialization_failed",
        }
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::InvalidInput => "输入内容无效或超过大小限制。".to_owned(),
            Self::Cancelled => "写作已取消。".to_owned(),
            Self::MaxStepsExceeded => "模型调用工具步数过多，请简化要求后重试。".to_owned(),
            Self::Llm(error) => match error {
                LlmError::RemoteProviderBlocked => {
                    "当前密级仅允许本地模型，请切换至本地 Ollama 服务。".to_owned()
                }
                LlmError::ProviderDisabled => "当前模型服务未启用，请在设置中启用。".to_owned(),
                LlmError::Timeout => "模型响应超时，请检查网络或切换模型重试。".to_owned(),
                LlmError::Network => "无法连接到模型服务，请检查服务地址和网络。".to_owned(),
                LlmError::HttpStatus(401 | 403) => {
                    "模型服务鉴权失败，请检查 API Key 是否正确。".to_owned()
                }
                LlmError::HttpStatus(429) => "模型服务限流，请稍后再试。".to_owned(),
                LlmError::HttpStatus(status) => format!("模型服务返回 HTTP {status} 错误。"),
                _ => format!("模型调用失败：{error}"),
            },
            Self::Serialization(_) => "内部数据序列化失败。".to_owned(),
        }
    }
}
