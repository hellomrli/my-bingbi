use crate::config::unix_millis;
use crate::{DocumentStore, StoreError};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct StoredConversation {
    pub document_id: String,
    pub declared_genre: Option<String>,
    /// Serialized JSON array of `ConversationMessage`.
    pub messages_json: String,
    pub updated_at: i64,
}

impl DocumentStore {
    /// Loads the stored conversation history for a document, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on SQLite failures.
    pub fn load_conversation(
        &self,
        document_id: &str,
    ) -> Result<Option<StoredConversation>, StoreError> {
        self.connection
            .query_row(
                "SELECT doc_id, declared_genre, messages_json, updated_at
                 FROM doc_conversations WHERE doc_id = ?1",
                params![document_id],
                |row| {
                    Ok(StoredConversation {
                        document_id: row.get(0)?,
                        declared_genre: row.get(1)?,
                        messages_json: row.get(2)?,
                        updated_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(StoreError::from)
    }

    /// Saves or replaces the conversation history for an existing document.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on SQLite or clock failures.
    pub fn save_conversation(
        &self,
        document_id: &str,
        declared_genre: Option<&str>,
        messages_json: &str,
    ) -> Result<(), StoreError> {
        let now = unix_millis()?;
        self.connection.execute(
            "INSERT INTO doc_conversations(doc_id, declared_genre, messages_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(doc_id) DO UPDATE SET
               declared_genre = excluded.declared_genre,
               messages_json = excluded.messages_json,
               updated_at = excluded.updated_at",
            params![document_id, declared_genre, messages_json, now],
        )?;
        Ok(())
    }

    /// Clears conversation messages for a document.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on SQLite failures.
    pub fn clear_conversation(&self, document_id: &str) -> Result<bool, StoreError> {
        Ok(self.connection.execute(
            "DELETE FROM doc_conversations WHERE doc_id = ?1",
            params![document_id],
        )? > 0)
    }
}
