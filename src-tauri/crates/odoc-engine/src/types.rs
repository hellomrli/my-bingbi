use odoc_lint::CheckupReport;
use odoc_llm::TokenUsage;
use odoc_model::{ODoc, SecurityLevel};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum WritingMode {
    /// Propose title + outline first and wait for user confirmation before drafting full prose.
    #[default]
    OutlineFirst,
    /// Draft the full document in one turn immediately.
    Direct,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct ReferenceAttachment {
    pub id: String,
    pub label: String,
    pub content: String,
    #[serde(default)]
    pub security_level: Option<SecurityLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct ToolTrace {
    pub tool_name: String,
    pub summary: String,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct ConversationMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub tool_traces: Vec<ToolTrace>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct AgentTurnInput {
    pub user_message: String,
    pub history: Vec<ConversationMessage>,
    pub document: ODoc,
    pub current_markdown: String,
    pub declared_genre: Option<String>,
    pub references: Vec<ReferenceAttachment>,
    pub reference_folders: Vec<PathBuf>,
    pub writing_mode: WritingMode,
    pub allow_skill_scripts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct AgentTurnOutcome {
    pub assistant_message: String,
    pub tool_traces: Vec<ToolTrace>,
    pub draft_updated: bool,
    pub title: String,
    pub markdown: String,
    pub document: ODoc,
    pub genre: Option<String>,
    pub checkup: Option<CheckupReport>,
    pub usage: TokenUsage,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    Thinking {
        message: String,
    },
    ToolStarted {
        tool_name: String,
        summary: String,
    },
    ToolFinished {
        tool_name: String,
        summary: String,
        ok: bool,
    },
    TextDelta {
        content: String,
    },
    DraftUpdated {
        title: String,
        markdown: String,
        document: Box<ODoc>,
        genre: Option<String>,
    },
    CheckupUpdated {
        report: Box<CheckupReport>,
    },
    Completed {
        outcome: Box<AgentTurnOutcome>,
    },
}
