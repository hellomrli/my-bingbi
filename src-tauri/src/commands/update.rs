//! Self-update check and install commands.

use crate::dto::UpdateCheckResult;
use crate::error::IpcError;
use tauri_plugin_updater::Error as UpdaterError;
use tauri_plugin_updater::UpdaterExt;

#[tauri::command]
pub(crate) async fn check_for_update<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<UpdateCheckResult, IpcError> {
    let current_version = app.package_info().version.to_string();
    let updater = app
        .updater()
        .map_err(|_| IpcError::new("update_unavailable", "更新服务未初始化。"))?;
    let update = updater.check().await.map_err(map_update_error)?;
    Ok(match update {
        Some(update) => UpdateCheckResult {
            available: true,
            version: Some(update.version.to_string()),
            current_version,
            installed: false,
        },
        None => UpdateCheckResult {
            available: false,
            version: None,
            current_version,
            installed: false,
        },
    })
}

#[tauri::command]
pub(crate) async fn apply_update<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<(), IpcError> {
    let updater = app
        .updater()
        .map_err(|_| IpcError::new("update_unavailable", "更新服务未初始化。"))?;
    let update = updater
        .check()
        .await
        .map_err(map_update_error)?
        .ok_or_else(|| IpcError::new("update_unavailable", "当前已是最新版本。"))?;
    update
        .download_and_install(|_bytes, _total| {}, || {})
        .await
        .map_err(map_install_error)?;
    app.request_restart();
    Ok(())
}

fn map_update_error(error: UpdaterError) -> IpcError {
    match error {
        UpdaterError::EmptyEndpoints => IpcError::new(
            "update_unconfigured",
            "更新通道未配置，请使用带更新公钥的正式构建。",
        ),
        UpdaterError::ReleaseNotFound => IpcError::new(
            "update_manifest_missing",
            "更新清单不存在；发布新版本后再试。",
        ),
        UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_) => IpcError::new(
            "update_platform_missing",
            "新版本没有提供当前平台的安装包。",
        ),
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) => IpcError::new(
            "update_network",
            "无法连接更新服务器，请检查网络或代理设置。",
        ),
        UpdaterError::Minisign(_) | UpdaterError::Base64(_) | UpdaterError::SignatureUtf8(_) => {
            IpcError::new(
                "update_signature_invalid",
                "更新包签名校验失败，已拒绝安装。",
            )
        }
        UpdaterError::UnsupportedOs | UpdaterError::UnsupportedArch => {
            IpcError::new("update_unsupported", "当前系统或架构不支持在线更新。")
        }
        UpdaterError::Semver(_) | UpdaterError::Serialization(_) | UpdaterError::UrlParse(_) => {
            IpcError::new("update_manifest_invalid", "更新清单格式不正确。")
        }
        _ => IpcError::new("update_check_failed", "检查更新失败，请稍后重试。"),
    }
}

fn map_install_error(error: UpdaterError) -> IpcError {
    match error {
        UpdaterError::Minisign(_) | UpdaterError::Base64(_) | UpdaterError::SignatureUtf8(_) => {
            IpcError::new(
                "update_signature_invalid",
                "更新包签名校验失败，已拒绝安装。",
            )
        }
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) => {
            IpcError::new("update_network", "更新包下载失败，请检查网络后重试。")
        }
        _ => IpcError::new("update_install_failed", "更新下载或安装失败，请稍后重试。"),
    }
}
