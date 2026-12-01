mod config;
mod conversation;
mod crash;
mod document;
mod error;
mod provider;
mod secret;

use crate::config::unix_millis;
use directories::ProjectDirs;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ts_rs::TS;

pub use config::{AppConfig, AppTheme};
pub use conversation::StoredConversation;
pub use crash::LocalCrashReporter;
pub use document::{DocumentSummary, DocumentVersionSummary, SaveDocumentResult};
pub use error::{SecretError, StoreError};
pub use secret::{KeyringSecretStore, MemorySecretStore, SecretStore};

pub const STORE_SCHEMA_VERSION: u32 = 3;
pub const DEFAULT_SECRET_SERVICE: &str = "cn.bingbi.workbench";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct CrashEvent {
    pub id: i64,
    pub kind: String,
    pub message: String,
    pub context_json: String,
    pub created_at: i64,
}

/// Emits the frontend declarations owned by this crate.
pub fn typescript_bindings() -> String {
    let declarations = [
        AppTheme::decl(),
        AppConfig::decl(),
        SaveDocumentResult::decl(),
        DocumentSummary::decl(),
        DocumentVersionSummary::decl(),
        StoredConversation::decl(),
        CrashEvent::decl(),
    ];
    format!(
        "// This file is generated from src-tauri/crates/odoc-store. Do not edit by hand.\n\n\
         import type {{ DocumentStatus, DocumentType }} from \"./bindings\";\n\nexport {}\n",
        declarations.join("\n\nexport ")
    )
}

pub struct DocumentStore {
    connection: Connection,
}

impl DocumentStore {
    /// Opens or creates a file-backed document store and applies pending migrations.
    ///
    /// # Errors
    ///
    /// Returns an error when the parent directory cannot be created, `SQLite` cannot open the
    /// database, a migration fails, or the database schema is newer than this application.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        let mut store = Self { connection };
        store.initialize(true)?;
        Ok(store)
    }

    /// Creates an initialized in-memory store for tests and transient workflows.
    ///
    /// # Errors
    ///
    /// Returns an error when `SQLite` initialization or the schema migration fails.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        let mut store = Self { connection };
        store.initialize(false)?;
        Ok(store)
    }

    /// Resolves the platform-specific default path for the application database.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ApplicationDirectoryUnavailable`] when no config dir exists.
    pub fn default_database_path() -> Result<PathBuf, StoreError> {
        let directories = ProjectDirs::from("cn", "Bingbi", "my-wordediter")
            .ok_or(StoreError::ApplicationDirectoryUnavailable)?;
        Ok(directories.config_dir().join("bingbi.sqlite3"))
    }

    /// Resolves the platform-specific user configuration directory.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ApplicationDirectoryUnavailable`] when no config dir exists.
    pub fn default_config_dir() -> Result<PathBuf, StoreError> {
        let directories = ProjectDirs::from("cn", "Bingbi", "my-wordediter")
            .ok_or(StoreError::ApplicationDirectoryUnavailable)?;
        Ok(directories.config_dir().to_path_buf())
    }

    pub(crate) fn record_crash_event_at(
        path: &Path,
        kind: &str,
        message: &str,
        context_json: &str,
    ) -> Result<(), StoreError> {
        let store = Self::open(path)?;
        store.connection.execute(
            "INSERT INTO crash_events(kind, message, context_json, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![kind, message, context_json, unix_millis()?],
        )?;
        Ok(())
    }

    /// Lists locally recorded crash events.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on SQLite query failure.
    pub fn list_crash_events(&self, limit: u32) -> Result<Vec<CrashEvent>, StoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, kind, message, context_json, created_at
             FROM crash_events ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |row| {
                Ok(CrashEvent {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    message: row.get(2)?,
                    context_json: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Deletes all crash events and returns the number of removed rows.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on SQLite failure.
    pub fn clear_crash_events(&self) -> Result<usize, StoreError> {
        Ok(self.connection.execute("DELETE FROM crash_events", [])?)
    }

    fn initialize(&mut self, file_backed: bool) -> Result<(), StoreError> {
        self.connection.busy_timeout(Duration::from_secs(5))?;
        self.connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        if file_backed {
            self.connection
                .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        }

        let current_version: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if current_version > STORE_SCHEMA_VERSION {
            return Err(StoreError::UnsupportedSchema {
                found: current_version,
                supported: STORE_SCHEMA_VERSION,
            });
        }
        if current_version == 0 {
            self.migrate_to_v1()?;
        }
        let v: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if v == 1 {
            self.migrate_to_v2()?;
        }
        let v: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if v == 2 {
            self.migrate_to_v3()?;
        }
        Ok(())
    }

    fn migrate_to_v1(&mut self) -> Result<(), StoreError> {
        let transaction = self.connection.transaction()?;
        transaction.execute_batch(SCHEMA_V1)?;
        transaction.pragma_update(None, "user_version", 1_u32)?;
        transaction.commit()?;
        Ok(())
    }

    fn migrate_to_v2(&mut self) -> Result<(), StoreError> {
        let transaction = self.connection.transaction()?;
        transaction.execute_batch(SCHEMA_V2)?;
        transaction.pragma_update(None, "user_version", 2_u32)?;
        transaction.commit()?;
        Ok(())
    }

    fn migrate_to_v3(&mut self) -> Result<(), StoreError> {
        let transaction = self.connection.transaction()?;
        transaction.execute_batch(SCHEMA_V3)?;
        transaction.pragma_update(None, "user_version", STORE_SCHEMA_VERSION)?;
        transaction.commit()?;
        Ok(())
    }
}

const SCHEMA_V1: &str = r"
CREATE TABLE IF NOT EXISTS documents (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL,
    doc_type      TEXT NOT NULL,
    odoc_json     TEXT NOT NULL,
    revision      INTEGER NOT NULL,
    status        TEXT NOT NULL,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_updated_at ON documents(updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_documents_doc_type ON documents(doc_type);

CREATE TABLE IF NOT EXISTS doc_versions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id        TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    seq           INTEGER NOT NULL,
    odoc_json     TEXT NOT NULL,
    odoc_revision INTEGER NOT NULL,
    stage         TEXT,
    created_at    INTEGER NOT NULL,
    UNIQUE(doc_id, seq)
);

CREATE INDEX IF NOT EXISTS idx_doc_versions_doc_seq ON doc_versions(doc_id, seq DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    key           TEXT PRIMARY KEY,
    value_json    TEXT NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS providers (
    id            TEXT PRIMARY KEY,
    kind          TEXT NOT NULL,
    display_name  TEXT NOT NULL,
    base_url      TEXT,
    model         TEXT NOT NULL,
    enabled       INTEGER NOT NULL DEFAULT 1,
    is_local      INTEGER NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);
";

const SCHEMA_V2: &str = r"
CREATE TABLE IF NOT EXISTS crash_events (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    kind           TEXT NOT NULL,
    message        TEXT NOT NULL,
    context_json   TEXT NOT NULL DEFAULT '{}',
    created_at     INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_crash_events_created_at ON crash_events(created_at DESC);
";

const SCHEMA_V3: &str = r"
CREATE TABLE IF NOT EXISTS doc_conversations (
    doc_id         TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    declared_genre TEXT,
    messages_json  TEXT NOT NULL DEFAULT '[]',
    updated_at     INTEGER NOT NULL
);
";

#[cfg(test)]
mod tests {
    use super::*;
    use odoc_model::ODoc;

    #[test]
    fn initializes_v3_schema_and_persists_conversations() {
        let mut store = DocumentStore::open_in_memory().expect("store should open");
        let doc = ODoc::empty();
        store
            .save_document(&doc, Some("initial"))
            .expect("save doc");
        store
            .save_conversation(&doc.id, Some("调研报告"), r#"[{"role":"user"}]"#)
            .expect("save conv");
        let loaded = store
            .load_conversation(&doc.id)
            .expect("load")
            .expect("exists");
        assert_eq!(loaded.declared_genre.as_deref(), Some("调研报告"));
        assert!(store.clear_conversation(&doc.id).expect("clear"));
        assert!(store.load_conversation(&doc.id).expect("load").is_none());
    }
}
