//! Kernel wiring for the Bingbi v2 desktop studio.

mod commands;
mod dto;
mod error;
mod state;
mod util;

use crate::state::AppState;
use crate::util::{builtin_skill_root, ensure_user_skill_root};
use odoc_skill::SkillRegistry;
use odoc_store::{DEFAULT_SECRET_SERVICE, DocumentStore, KeyringSecretStore, LocalCrashReporter};
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let database_path = DocumentStore::default_database_path()?;
            let documents = DocumentStore::open(&database_path)?;
            let crash_reporter = LocalCrashReporter::new(
                &database_path,
                env!("CARGO_PKG_VERSION"),
                documents.app_config()?.crash_reporting_enabled,
            );
            crash_reporter.install();
            let secrets = KeyringSecretStore::new(DEFAULT_SECRET_SERVICE)?;

            let updater_pubkey = app
                .config()
                .plugins
                .0
                .get("updater")
                .and_then(|config| config.get("pubkey"))
                .and_then(|pubkey| pubkey.as_str())
                .map(str::trim)
                .filter(|pubkey| !pubkey.is_empty());
            if let Some(pubkey) = updater_pubkey {
                app.handle().plugin(
                    tauri_plugin_updater::Builder::new()
                        .pubkey(pubkey.to_owned())
                        .build(),
                )?;
            }

            let builtin_skills = builtin_skill_root(app)?;
            let user_skills = DocumentStore::default_config_dir()?.join("skills");
            ensure_user_skill_root(&user_skills)?;
            let (skills, skill_issues) =
                SkillRegistry::load_with_roots(Some(&builtin_skills), Some(&user_skills));

            app.manage(AppState {
                documents: Mutex::new(documents),
                secrets: Box::new(secrets),
                crash_reporter,
                skills: Mutex::new(skills),
                skill_issues: Mutex::new(skill_issues),
                builtin_skill_root: builtin_skills,
                user_skill_root: user_skills,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Document & Markdown sync
            commands::document::create_empty_document,
            commands::document::backend_version,
            commands::document::apply_markdown_to_document,
            commands::document::odoc_to_markdown_text,
            commands::document::save_document,
            commands::document::load_document,
            commands::document::list_documents,
            commands::document::delete_document,
            commands::document::list_document_versions,
            commands::document::load_document_version,
            commands::document::restore_document_version,
            commands::document::diff_document_versions,
            commands::document::import_docx,
            commands::document::extract_reference_text,
            commands::document::read_dropped_reference,
            // Conversational writing agent
            commands::engine::agent_send,
            commands::engine::load_conversation,
            commands::engine::clear_conversation,
            // Non-blocking checkup
            commands::lint::checkup_document_now,
            commands::lint::checkup_markdown_now,
            // Skills management
            commands::config::list_skills,
            commands::config::user_skill_root,
            commands::config::skill_load_issues,
            commands::config::import_skill_dir,
            commands::config::remove_user_skill,
            commands::config::reload_skills,
            commands::config::open_skills_folder,
            commands::config::pick_directory,
            commands::config::open_reference_folder,
            // Config, providers & secrets
            commands::config::load_app_config,
            commands::config::save_app_config,
            commands::config::list_provider_profiles,
            commands::config::save_provider_profile,
            commands::config::set_provider_secret,
            commands::config::has_provider_secret,
            commands::config::delete_provider_secret,
            commands::config::list_crash_events,
            commands::config::clear_crash_events,
            commands::model::test_provider_connection,
            commands::model::list_provider_models,
            // Export (GB/T 9704 DOCX / Template / Typst PDF)
            commands::export::export_docx,
            commands::export::export_pdf,
            commands::export::export_capabilities,
            commands::export::save_docx_template,
            commands::export::delete_docx_template,
            // Self update
            commands::update::check_for_update,
            commands::update::apply_update,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build the Bingbi desktop application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested {
                api, code: None, ..
            } = event
                && let Some(window) = app.get_webview_window("main")
            {
                api.prevent_exit();
                let _ = window.close();
            }
        });
}
