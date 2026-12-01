//! Helpers shared across IPC command modules.

use crate::error::{IpcError, map_llm_error, map_secret_error, map_store_error};
use crate::state::AppState;
use odoc_export::Gb9704Style;
use odoc_llm::{ProviderClient, ProviderKind};
use odoc_skill::SkillRegistry;
use odoc_store::DocumentStore;
use std::path::PathBuf;
use tauri::Manager;

pub(crate) const MAX_DRAFT_MATERIAL_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn lock_documents<'a>(
    state: &'a AppState,
) -> Result<std::sync::MutexGuard<'a, DocumentStore>, IpcError> {
    state
        .documents
        .lock()
        .map_err(|_| IpcError::new("store_unavailable", "本地文档库暂不可用。"))
}

pub(crate) fn lock_skills<'a>(
    state: &'a AppState,
) -> Result<std::sync::MutexGuard<'a, SkillRegistry>, IpcError> {
    state
        .skills
        .lock()
        .map_err(|_| IpcError::new("skill_unavailable", "技能注册表暂不可用。"))
}

pub(crate) fn active_skills(state: &AppState) -> Result<SkillRegistry, IpcError> {
    let config = lock_documents(state)?
        .app_config()
        .map_err(map_store_error)?;
    let skills = lock_skills(state)?;
    Ok(skills.active(&config.active_skill_ids))
}

pub(crate) fn reload_skill_registry(state: &AppState) -> Result<(), IpcError> {
    let (loaded, issues) = SkillRegistry::load_with_roots(
        Some(&state.builtin_skill_root),
        Some(&state.user_skill_root),
    );
    *lock_skills(state)? = loaded;
    if let Ok(mut guard) = state.skill_issues.lock() {
        *guard = issues;
    }
    Ok(())
}

pub(crate) fn provider_secret_account(provider_id: &str) -> Result<String, IpcError> {
    let valid = !provider_id.is_empty()
        && provider_id.len() <= 64
        && provider_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(format!("provider:{provider_id}:api-key"))
    } else {
        Err(IpcError::new("invalid_input", "模型服务标识格式无效。"))
    }
}

pub(crate) fn builtin_skill_root<R: tauri::Runtime>(
    app: &tauri::App<R>,
) -> Result<PathBuf, tauri::Error> {
    if cfg!(debug_assertions) {
        Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../skills"))
    } else {
        Ok(app.path().resource_dir()?.join("skills"))
    }
}

pub(crate) fn ensure_user_skill_root(root: &std::path::Path) -> Result<(), std::io::Error> {
    std::fs::create_dir_all(root)?;
    let readme = root.join("README.md");
    if !readme.exists() {
        std::fs::write(
            readme,
            "# 秉笔用户写作技能目录\n\n\
             将任意符合 `SKILL.md` 标准的写作技能文件夹放到此目录下即可生效，\
             例如直接放入 `lieflat-gongwen` 整个文件夹，然后在「设置 → 技能与参考」中点击刷新或直接导入。\n",
        )?;
    }
    Ok(())
}

pub(crate) fn export_style(state: &AppState) -> Result<Gb9704Style, IpcError> {
    let mappings = lock_documents(state)?
        .app_config()
        .map_err(map_store_error)?
        .font_mappings;
    Ok(Gb9704Style::default().with_font_mappings(&mappings))
}

pub(crate) fn provider_client(
    state: &AppState,
    provider_id: &str,
) -> Result<ProviderClient, IpcError> {
    let profile = lock_documents(state)?
        .provider_profile(provider_id)
        .map_err(map_store_error)?;
    let api_key = if matches!(
        profile.kind,
        ProviderKind::OpenAiCompatible | ProviderKind::Anthropic
    ) {
        let account = provider_secret_account(provider_id)?;
        state
            .secrets
            .get_secret(&account)
            .map_err(map_secret_error)?
    } else {
        None
    };
    ProviderClient::new(profile, api_key).map_err(map_llm_error)
}
