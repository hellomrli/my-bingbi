//! Fast, non-blocking document checkup command (native `lieflat-gongwen` metrics + placeholders).

use odoc_lint::{CheckupReport, checkup_document, checkup_markdown};
use odoc_model::ODoc;

#[tauri::command]
pub(crate) fn checkup_document_now(
    document: ODoc,
    declared_genre: Option<String>,
) -> CheckupReport {
    checkup_document(&document, declared_genre.as_deref())
}

#[tauri::command]
pub(crate) fn checkup_markdown_now(
    title: String,
    markdown: String,
    declared_genre: Option<String>,
) -> CheckupReport {
    checkup_markdown(&title, &markdown, declared_genre.as_deref())
}
