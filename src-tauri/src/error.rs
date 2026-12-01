//! IPC error type and error-mapping helpers.

use odoc_engine::EngineError;
use odoc_export::ExportError;
use odoc_llm::LlmError;
use odoc_skill::SkillError;
use odoc_store::{SecretError, StoreError};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IpcError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl IpcError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub(crate) fn map_store_error(error: StoreError) -> IpcError {
    match error {
        StoreError::DocumentNotFound(_) | StoreError::VersionNotFound { .. } => {
            IpcError::new("document_not_found", "没有找到指定的公文或版本。")
        }
        StoreError::ProviderNotFound(_) => {
            IpcError::new("provider_not_found", "没有找到指定的模型服务。")
        }
        StoreError::InvalidDocument(_)
        | StoreError::InvalidSettingKey(_)
        | StoreError::InvalidSession(_)
        | StoreError::InvalidProviderConfiguration
        | StoreError::InvalidKnowledgeBaseConfiguration => {
            IpcError::new("invalid_input", "提交的数据格式无效。")
        }
        StoreError::StaleRevision { .. } => IpcError::new(
            "stale_revision",
            "检测到较新的已保存版本，请重新打开公文后再修改。",
        ),
        StoreError::DocumentConflict(_) => {
            IpcError::new("document_conflict", "运行期间文档已变更，未覆盖当前内容。")
        }
        StoreError::Serialization(_) => {
            IpcError::new("serialization_failed", "公文数据无法序列化。")
        }
        StoreError::Sqlite(_)
        | StoreError::Io(_)
        | StoreError::ApplicationDirectoryUnavailable
        | StoreError::UnsupportedSchema { .. }
        | StoreError::SessionNotFound(_)
        | StoreError::InvalidSystemClock => {
            IpcError::new("store_unavailable", "本地文档库暂不可用。")
        }
    }
}

pub(crate) fn map_llm_error(error: LlmError) -> IpcError {
    IpcError::new(error.code(), error.user_message())
}

pub(crate) fn map_engine_error(error: EngineError) -> IpcError {
    IpcError::new(error.code(), error.user_message())
}

pub(crate) fn map_skill_error(error: SkillError) -> IpcError {
    match error {
        SkillError::MissingSkillManifest(_) => IpcError::new(
            "skill_invalid",
            "所选目录中未找到 SKILL.md，请选择合法的 Agent Skill 目录（如 lieflat-gongwen）。",
        ),
        SkillError::InvalidDirectory(_) => IpcError::new("skill_invalid", "所选路径不是有效目录。"),
        SkillError::SymlinkNotAllowed(_) | SkillError::UnsafePath(_) => IpcError::new(
            "skill_unsafe",
            "技能目录包含不安全的路径或符号链接，已拒绝导入。",
        ),
        SkillError::SkillLimitExceeded(_) | SkillError::FileTooLarge { .. } => {
            IpcError::new("skill_too_large", "技能目录超出体积或文件数限制。")
        }
        other => IpcError::new("skill_error", format!("技能加载或导入失败：{other}")),
    }
}

pub(crate) fn map_export_error(_error: ExportError) -> IpcError {
    IpcError::new("export_failed", "DOCX 文件生成失败。")
}

pub(crate) fn map_import_error(error: ExportError) -> IpcError {
    match error {
        ExportError::PackageTooLarge => {
            IpcError::new("import_too_large", "DOCX 文件超过 64 MiB，无法导入。")
        }
        _ => IpcError::new("import_failed", "DOCX 文件结构无效或无法读取。"),
    }
}

pub(crate) fn map_reference_error(error: ExportError) -> IpcError {
    match error {
        ExportError::PackageTooLarge => IpcError::new(
            "reference_too_large",
            "参考文件超过 64 MiB，内部内容超过安全限制，或提取文字超过 2 MiB。",
        ),
        ExportError::UnsupportedReferenceFormat => IpcError::new(
            "reference_unsupported",
            "暂不支持该参考文件格式。支持 PDF、OFD、DOC、DOCX、XLSX、XLS 和 WPS。",
        ),
        _ => IpcError::new(
            "reference_invalid",
            "参考文件结构无效、已加密、为纯扫描件，或没有可提取的文字。",
        ),
    }
}

pub(crate) fn map_template_error(error: ExportError) -> IpcError {
    match error {
        ExportError::TemplateMarkerMissing => IpcError::new(
            "template_marker_missing",
            "DOCX 模板须包含独立的 BINGBI_BODY 占位段落。",
        ),
        ExportError::PackageTooLarge => {
            IpcError::new("template_too_large", "DOCX 模板超过 64 MiB，无法保存。")
        }
        _ => IpcError::new("template_invalid", "DOCX 模板结构无效或无法读取。"),
    }
}

pub(crate) fn map_secret_error(_error: SecretError) -> IpcError {
    IpcError::new(
        "secret_store_unavailable",
        "系统凭据库不可用或处于锁定状态。",
    )
}

pub(crate) fn map_pdf_error(error: ExportError) -> IpcError {
    let message = match error {
        ExportError::FontRead(..) | ExportError::InvalidFont(..) => {
            "PDF 生成失败：未找到可用的中文字体。"
        }
        ExportError::TypstCompile(..) | ExportError::TypstPdfExport(..) => {
            "PDF 生成失败：文档排版失败。"
        }
        _ => "PDF 生成失败。",
    };
    IpcError::new("export_failed", message)
}
