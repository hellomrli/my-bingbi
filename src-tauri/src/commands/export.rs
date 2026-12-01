//! Non-blocking DOCX and PDF export and template management.

use crate::dto::{DocxExportResult, ExportCapabilities, PdfExportResult};
use crate::error::{
    IpcError, map_export_error, map_pdf_error, map_store_error, map_template_error,
};
use crate::state::AppState;
use crate::util::{export_style, lock_documents};
use odoc_export::{
    Gb9704Style, discover_system_fonts, odoc_to_typst, print_html, render_typst_pdf,
    resolve_font_path, validate_docx_template, write_docx_with_style, write_docx_with_template,
};
use std::path::PathBuf;
use tauri::State;

/// Exports the stored ODoc to DOCX using either a configured institution template or strict
/// GB/T 9704-2012 layout. Never blocks export on placeholder or metric hints.
#[tauri::command(async)]
pub(crate) fn export_docx(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<DocxExportResult, IpcError> {
    let document = lock_documents(&state)?
        .get_document(&document_id)
        .map_err(map_store_error)?;
    let style = export_style(&state)?;
    let template = lock_documents(&state)?
        .get_setting::<Vec<u8>>("export.docx_template")
        .map_err(map_store_error)?;
    if let Some(template) = template {
        match write_docx_with_template(&document, &template, &style) {
            Ok(bytes) => {
                return Ok(DocxExportResult {
                    bytes,
                    used_template: true,
                    fallback_reason: None,
                });
            }
            Err(_) => {
                let bytes = write_docx_with_style(&document, &style).map_err(map_export_error)?;
                return Ok(DocxExportResult {
                    bytes,
                    used_template: false,
                    fallback_reason: Some(
                        "自定义模板不可用，已回退到 GB/T 9704 严格生成。".to_owned(),
                    ),
                });
            }
        }
    }
    Ok(DocxExportResult {
        bytes: write_docx_with_style(&document, &style).map_err(map_export_error)?,
        used_template: false,
        fallback_reason: None,
    })
}

#[tauri::command(async)]
pub(crate) fn export_pdf(
    state: State<'_, AppState>,
    document_id: String,
) -> Result<PdfExportResult, IpcError> {
    let document = lock_documents(&state)?
        .get_document(&document_id)
        .map_err(map_store_error)?;
    let style = export_style(&state)?;
    let fonts = typst_fonts(&style);
    if fonts.is_empty() {
        return Ok(PdfExportResult::PrintPreview {
            html: print_html(&document, &style),
        });
    }
    let source = odoc_to_typst(&document, &style);
    let bytes = render_typst_pdf(&source, &fonts).map_err(map_pdf_error)?;
    Ok(PdfExportResult::Pdf { bytes })
}

fn typst_fonts(style: &Gb9704Style) -> Vec<(String, PathBuf)> {
    let system_fonts = discover_system_fonts();
    let families = [
        &style.fonts.title,
        &style.fonts.body,
        &style.fonts.heading_l1,
        &style.fonts.heading_l2,
        &style.fonts.heading_l3,
        &style.fonts.heading_l4,
        &style.fonts.document_number,
    ];
    let mut seen = std::collections::HashSet::new();
    let mut fonts = Vec::new();
    for family in families {
        if !seen.insert(family.font.as_str()) {
            continue;
        }
        if let Some(path) = resolve_font_path(&family.font, &system_fonts) {
            fonts.push((family.font.clone(), path));
        }
    }
    fonts
}

#[tauri::command]
pub(crate) fn export_capabilities(
    state: State<'_, AppState>,
) -> Result<ExportCapabilities, IpcError> {
    let custom_template_configured = lock_documents(&state)?
        .get_setting::<Vec<u8>>("export.docx_template")
        .map_err(map_store_error)?
        .is_some();
    Ok(ExportCapabilities {
        custom_template_configured,
    })
}

#[tauri::command(async)]
pub(crate) fn save_docx_template(
    state: State<'_, AppState>,
    bytes: Vec<u8>,
) -> Result<(), IpcError> {
    validate_docx_template(&bytes).map_err(map_template_error)?;
    lock_documents(&state)?
        .set_setting("export.docx_template", &bytes)
        .map_err(map_store_error)
}

#[tauri::command]
pub(crate) fn delete_docx_template(state: State<'_, AppState>) -> Result<(), IpcError> {
    lock_documents(&state)?
        .delete_setting("export.docx_template")
        .map(|_| ())
        .map_err(map_store_error)
}
