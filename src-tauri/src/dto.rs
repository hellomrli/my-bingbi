//! Request and response payloads serialized across the IPC boundary.

use odoc_engine::{ConversationMessage, ReferenceAttachment, WritingMode};
use odoc_model::ODoc;
use odoc_store::SaveDocumentResult;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentSendRequest {
    pub(crate) document_id: String,
    pub(crate) provider_id: String,
    pub(crate) message: String,
    #[serde(default)]
    pub(crate) current_markdown: Option<String>,
    #[serde(default)]
    pub(crate) declared_genre: Option<String>,
    #[serde(default)]
    pub(crate) references: Vec<ReferenceAttachment>,
    #[serde(default)]
    pub(crate) writing_mode: Option<WritingMode>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadedConversationPayload {
    pub(crate) document_id: String,
    pub(crate) declared_genre: Option<String>,
    pub(crate) messages: Vec<ConversationMessage>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VersionDiff {
    pub(crate) document_id: String,
    pub(crate) left_seq: u32,
    pub(crate) right_seq: u32,
    pub(crate) left_text: String,
    pub(crate) right_text: String,
    pub(crate) added_lines: u32,
    pub(crate) removed_lines: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RestoreVersionResult {
    pub(crate) document: ODoc,
    pub(crate) saved: SaveDocumentResult,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DocxExportResult {
    pub(crate) bytes: Vec<u8>,
    pub(crate) used_template: bool,
    pub(crate) fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum PdfExportResult {
    Pdf { bytes: Vec<u8> },
    PrintPreview { html: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportCapabilities {
    pub(crate) custom_template_configured: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateCheckResult {
    pub(crate) available: bool,
    pub(crate) version: Option<String>,
    pub(crate) current_version: String,
    pub(crate) installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DroppedReference {
    pub(crate) file_name: String,
    pub(crate) text: String,
}
