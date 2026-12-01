//! Configuration, credentials, and Skill management commands.

use crate::error::{IpcError, map_secret_error, map_skill_error, map_store_error};
use crate::state::AppState;
use crate::util::{lock_documents, lock_skills, provider_secret_account, reload_skill_registry};
use odoc_llm::{ProviderProfile, ProviderProfileInput};
use odoc_skill::{SkillSummary, import_skill_directory, remove_user_skill as delete_skill_dir};
use odoc_store::{AppConfig, CrashEvent};
use tauri::State;

#[tauri::command]
pub(crate) fn list_skills(state: State<'_, AppState>) -> Result<Vec<SkillSummary>, IpcError> {
    Ok(lock_skills(&state)?.summaries())
}

#[tauri::command]
pub(crate) fn user_skill_root(state: State<'_, AppState>) -> String {
    state.user_skill_root.to_string_lossy().into_owned()
}

#[tauri::command]
pub(crate) fn skill_load_issues(state: State<'_, AppState>) -> Vec<String> {
    state
        .skill_issues
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn import_skill_dir(
    state: State<'_, AppState>,
    source_dir: String,
) -> Result<SkillSummary, IpcError> {
    let trimmed = source_dir.trim();
    if trimmed.is_empty() {
        return Err(IpcError::new(
            "invalid_input",
            "请输入或选择要导入的 Skill 文件夹路径。",
        ));
    }
    let summary =
        import_skill_directory(trimmed, &state.user_skill_root).map_err(map_skill_error)?;
    reload_skill_registry(&state)?;
    Ok(summary)
}

#[tauri::command]
pub(crate) fn remove_user_skill(
    state: State<'_, AppState>,
    skill_id: String,
) -> Result<bool, IpcError> {
    let removed = delete_skill_dir(&skill_id, &state.user_skill_root).map_err(map_skill_error)?;
    reload_skill_registry(&state)?;
    Ok(removed)
}

#[tauri::command]
pub(crate) fn reload_skills(state: State<'_, AppState>) -> Result<Vec<SkillSummary>, IpcError> {
    reload_skill_registry(&state)?;
    Ok(lock_skills(&state)?.summaries())
}

#[tauri::command]
pub(crate) fn open_skills_folder(state: State<'_, AppState>) -> Result<(), IpcError> {
    std::fs::create_dir_all(&state.user_skill_root)
        .map_err(|_| IpcError::new("skill_error", "无法创建或访问技能目录。"))?;
    open::that(&state.user_skill_root)
        .map_err(|_| IpcError::new("skill_error", "无法在系统文件管理器中打开技能目录。"))
}

#[tauri::command]
pub(crate) async fn pick_directory(title: Option<String>) -> Result<Option<String>, IpcError> {
    let dialog_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
        .unwrap_or("选择文件夹")
        .to_owned();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title(&dialog_title)
            .pick_folder()
    })
    .await
    .map_err(|_| IpcError::new("dialog_error", "无法打开系统文件夹选择对话框。"))?;
    Ok(picked.map(|path| path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub(crate) fn open_reference_folder(
    state: State<'_, AppState>,
    index: usize,
) -> Result<(), IpcError> {
    let config = lock_documents(&state)?
        .app_config()
        .map_err(map_store_error)?;
    let Some(folder) = config.reference_folders.get(index) else {
        return Err(IpcError::new("invalid_input", "未找到对应的本地参考目录。"));
    };
    let path = std::path::Path::new(folder);
    if !path.is_dir() {
        return Err(IpcError::new(
            "reference_unreadable",
            "该参考目录不存在或无法访问。",
        ));
    }
    open::that(path)
        .map_err(|_| IpcError::new("reference_unreadable", "无法在系统文件管理器中打开该目录。"))
}

#[tauri::command]
pub(crate) fn list_crash_events(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<CrashEvent>, IpcError> {
    let limit = limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(IpcError::new("invalid_input", "诊断记录数量范围无效。"));
    }
    lock_documents(&state)?
        .list_crash_events(limit)
        .map_err(map_store_error)
}

#[tauri::command]
pub(crate) fn clear_crash_events(state: State<'_, AppState>) -> Result<u32, IpcError> {
    let deleted = lock_documents(&state)?
        .clear_crash_events()
        .map_err(map_store_error)?;
    Ok(deleted.try_into().unwrap_or(u32::MAX))
}

#[tauri::command]
pub(crate) fn load_app_config(state: State<'_, AppState>) -> Result<AppConfig, IpcError> {
    lock_documents(&state)?
        .app_config()
        .map_err(map_store_error)
}

#[tauri::command]
pub(crate) fn save_app_config(
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<(), IpcError> {
    validate_app_config(&config)?;
    lock_documents(&state)?
        .save_app_config(&config)
        .map_err(map_store_error)?;
    state
        .crash_reporter
        .set_enabled(config.crash_reporting_enabled);
    Ok(())
}

#[tauri::command]
pub(crate) fn list_provider_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderProfile>, IpcError> {
    lock_documents(&state)?
        .list_provider_profiles()
        .map_err(map_store_error)
}

#[tauri::command]
pub(crate) fn save_provider_profile(
    state: State<'_, AppState>,
    profile: ProviderProfileInput,
) -> Result<ProviderProfile, IpcError> {
    lock_documents(&state)?
        .save_provider_profile(profile)
        .map_err(map_store_error)
}

#[tauri::command]
pub(crate) fn set_provider_secret(
    state: State<'_, AppState>,
    provider_id: String,
    secret: String,
) -> Result<(), IpcError> {
    let account = provider_secret_account(&provider_id)?;
    state
        .secrets
        .set_secret(&account, &secret)
        .map_err(map_secret_error)
}

#[tauri::command]
pub(crate) fn has_provider_secret(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<bool, IpcError> {
    let account = provider_secret_account(&provider_id)?;
    state.secrets.has_secret(&account).map_err(map_secret_error)
}

#[tauri::command]
pub(crate) fn delete_provider_secret(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<bool, IpcError> {
    let account = provider_secret_account(&provider_id)?;
    state
        .secrets
        .delete_secret(&account)
        .map_err(map_secret_error)
}

fn validate_app_config(config: &AppConfig) -> Result<(), IpcError> {
    let mode_valid = matches!(config.writing_mode.as_str(), "outline_first" | "direct");
    let mappings_valid = config.font_mappings.len() <= 128
        && config.font_mappings.iter().all(|(source, target)| {
            !source.trim().is_empty()
                && source.len() <= 256
                && !target.trim().is_empty()
                && target.len() <= 256
                && !source.chars().any(char::is_control)
                && !target.chars().any(char::is_control)
        });
    let skills_valid = config.active_skill_ids.len() <= 128
        && config.active_skill_ids.iter().all(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        });
    let folders_valid = config.reference_folders.len() <= 16
        && config.reference_folders.iter().all(|folder| {
            let trimmed = folder.trim();
            !trimmed.is_empty() && trimmed.len() <= 1024 && !trimmed.chars().any(char::is_control)
        });
    if mode_valid && mappings_valid && skills_valid && folders_valid {
        Ok(())
    } else {
        Err(IpcError::new("invalid_input", "应用设置格式无效。"))
    }
}
