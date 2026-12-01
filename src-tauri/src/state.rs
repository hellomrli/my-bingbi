//! Shared runtime state for IPC commands.

use odoc_skill::SkillRegistry;
use odoc_store::{DocumentStore, LocalCrashReporter, SecretStore};
use std::path::PathBuf;
use std::sync::Mutex;

pub(crate) struct AppState {
    pub(crate) documents: Mutex<DocumentStore>,
    pub(crate) secrets: Box<dyn SecretStore>,
    pub(crate) crash_reporter: LocalCrashReporter,
    pub(crate) skills: Mutex<SkillRegistry>,
    pub(crate) skill_issues: Mutex<Vec<String>>,
    pub(crate) builtin_skill_root: PathBuf,
    pub(crate) user_skill_root: PathBuf,
}
