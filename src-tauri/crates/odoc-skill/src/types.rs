use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

#[derive(Debug, Error)]
pub enum SkillError {
    #[error("skill root is not a valid directory: {0}")]
    InvalidDirectory(String),
    #[error("missing SKILL.md in directory: {0}")]
    MissingSkillManifest(String),
    #[error("symlinks are not allowed inside skills: {0}")]
    SymlinkNotAllowed(String),
    #[error("invalid or unsafe resource path: {0}")]
    UnsafePath(String),
    #[error("skill not found: {0}")]
    SkillNotFound(String),
    #[error("file not found in skill: {0}")]
    FileNotFound(String),
    #[error("file exceeds size limit ({limit} bytes): {path}")]
    FileTooLarge { path: String, limit: u64 },
    #[error("skill exceeds limit: {0}")]
    SkillLimitExceeded(&'static str),
    #[error("unsupported or disallowed script: {0}")]
    DisallowedScript(String),
    #[error("script execution failed: {0}")]
    ScriptFailed(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum SkillSource {
    Builtin,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SkillSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: SkillSource,
    pub has_scripts: bool,
    pub file_count: u32,
    pub root_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SkillFileEntry {
    pub path: String,
    pub size_bytes: u64,
    pub is_script: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SkillFileSlice {
    pub path: String,
    pub total_lines: usize,
    pub start_line: usize,
    pub end_line: usize,
    pub content: String,
    pub truncated: bool,
}
