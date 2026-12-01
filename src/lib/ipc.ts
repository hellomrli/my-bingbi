import { Channel, invoke } from "@tauri-apps/api/core";
import { createLocalEmptyDocument, odocToMarkdownLocally } from "./markdown";
import type {
  AgentEvent,
  AgentTurnOutcome,
  AppConfig,
  CheckupReport,
  ConnectionTestResult,
  DocumentSummary,
  DocumentVersionSummary,
  DocxExportResult,
  DroppedReference,
  ExportCapabilities,
  LoadedConversationPayload,
  ODoc,
  PdfExportResult,
  ProviderProfile,
  ProviderProfileInput,
  ReferenceAttachment,
  RestoreVersionResult,
  SaveDocumentResult,
  SkillSummary,
  UpdateCheckResult,
  VersionDiff,
  WritingMode,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export class IpcError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "IpcError";
    this.code = code;
  }
}

export function isDesktopRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export function ipcErrorMessage(error: unknown): string {
  if (error instanceof IpcError) return error.message;
  if (error && typeof error === "object" && "message" in error && typeof (error as { message?: unknown }).message === "string") {
    return (error as { message: string }).message;
  }
  if (error instanceof Error && error.message) return error.message;
  return "操作未能完成，请稍后重试。";
}

async function callKernel<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (error && typeof error === "object" && "code" in error && "message" in error) {
      const payload = error as { code: unknown; message: unknown };
      throw new IpcError(String(payload.code), String(payload.message));
    }
    throw new IpcError("ipc_failed", ipcErrorMessage(error));
  }
}

export const defaultAppConfig: AppConfig = {
  schemaVersion: 2,
  theme: "system",
  autosaveEnabled: true,
  writingMode: "outline_first",
  fontMappings: {},
  activeSkillIds: [],
  referenceFolders: [],
  allowSkillScripts: false,
  autoUpdateEnabled: true,
  crashReportingEnabled: false,
};

const browserDocuments = new Map<string, ODoc>();

export async function backendVersion(): Promise<string> {
  if (!isDesktopRuntime()) return "browser-preview 2.0.0";
  return callKernel<string>("backend_version");
}

export async function createEmptyDocument(): Promise<ODoc> {
  if (!isDesktopRuntime()) return createLocalEmptyDocument();
  return callKernel<ODoc>("create_empty_document");
}

export async function saveDocument(document: ODoc, stage?: string): Promise<SaveDocumentResult> {
  if (!isDesktopRuntime()) {
    browserDocuments.set(document.id, structuredClone(document));
    return {
      documentId: document.id,
      revision: document.revision,
      versionSeq: 1,
      versionCreated: true,
      savedAt: Date.now(),
    };
  }
  return callKernel<SaveDocumentResult>("save_document", { document, stage: stage ?? null });
}

export async function loadDocument(id: string): Promise<ODoc> {
  if (!isDesktopRuntime()) {
    const found = browserDocuments.get(id);
    if (!found) throw new IpcError("document_not_found", "未找到该文档。");
    return structuredClone(found);
  }
  return callKernel<ODoc>("load_document", { id });
}

export async function listDocuments(limit = 50): Promise<DocumentSummary[]> {
  if (!isDesktopRuntime()) {
    return [...browserDocuments.values()].map((doc) => ({
      id: doc.id,
      title: doc.body.title.text || "未命名公文",
      docType: doc.meta.docType,
      revision: doc.revision,
      status: doc.meta.status,
      versionCount: 1,
      createdAt: Date.now(),
      updatedAt: Date.now(),
    }));
  }
  return callKernel<DocumentSummary[]>("list_documents", { limit });
}

export async function deleteDocument(id: string): Promise<boolean> {
  if (!isDesktopRuntime()) return browserDocuments.delete(id);
  return callKernel<boolean>("delete_document", { id });
}

export async function listDocumentVersions(documentId: string): Promise<DocumentVersionSummary[]> {
  if (!isDesktopRuntime()) return [];
  return callKernel<DocumentVersionSummary[]>("list_document_versions", { documentId });
}

export async function diffDocumentVersions(documentId: string, leftSeq: number, rightSeq: number): Promise<VersionDiff> {
  return callKernel<VersionDiff>("diff_document_versions", { documentId, leftSeq, rightSeq });
}

export async function restoreDocumentVersion(documentId: string, seq: number): Promise<RestoreVersionResult> {
  return callKernel<RestoreVersionResult>("restore_document_version", { documentId, seq });
}

export async function importDocx(bytes: Uint8Array): Promise<RestoreVersionResult> {
  return callKernel<RestoreVersionResult>("import_docx", { bytes: Array.from(bytes) });
}

export async function extractReferenceText(fileName: string, bytes: Uint8Array): Promise<string> {
  return callKernel<string>("extract_reference_text", { fileName, bytes: Array.from(bytes) });
}

export async function extractDocxText(bytes: Uint8Array): Promise<string> {
  return extractReferenceText("reference.docx", bytes);
}

export async function readDroppedReference(path: string): Promise<DroppedReference> {
  return callKernel<DroppedReference>("read_dropped_reference", { path });
}

export async function odocToMarkdownText(document: ODoc): Promise<string> {
  if (!isDesktopRuntime()) return odocToMarkdownLocally(document);
  return callKernel<string>("odoc_to_markdown_text", { document });
}

// ── Conversational Agent ──

export interface AgentSendPayload {
  documentId: string;
  providerId: string;
  message: string;
  currentMarkdown?: string;
  declaredGenre?: string | null;
  references?: ReferenceAttachment[];
  writingMode?: WritingMode;
}

export async function agentSend(
  request: AgentSendPayload,
  onEvent: (event: AgentEvent) => void,
): Promise<AgentTurnOutcome> {
  if (!isDesktopRuntime()) {
    throw new IpcError("desktop_required", "浏览器预览不调用模型，请在桌面版使用 AI 写作。");
  }
  const channel = new Channel<AgentEvent>();
  channel.onmessage = onEvent;
  return callKernel<AgentTurnOutcome>("agent_send", { request, onEvent: channel });
}

export async function loadConversation(documentId: string): Promise<LoadedConversationPayload> {
  if (!isDesktopRuntime()) {
    return { documentId, declaredGenre: null, messages: [] };
  }
  return callKernel<LoadedConversationPayload>("load_conversation", { documentId });
}

export async function clearConversation(documentId: string): Promise<boolean> {
  if (!isDesktopRuntime()) return true;
  return callKernel<boolean>("clear_conversation", { documentId });
}

// ── Checkup ──

export async function checkupDocumentNow(document: ODoc, declaredGenre?: string | null): Promise<CheckupReport> {
  if (!isDesktopRuntime()) {
    return browserFallbackCheckup(document.body.title.text, odocToMarkdownLocally(document));
  }
  return callKernel<CheckupReport>("checkup_document_now", {
    document,
    declaredGenre: declaredGenre ?? null,
  });
}

export async function checkupMarkdownNow(
  title: string,
  markdown: string,
  declaredGenre?: string | null,
): Promise<CheckupReport> {
  if (!isDesktopRuntime()) {
    return browserFallbackCheckup(title, markdown);
  }
  return callKernel<CheckupReport>("checkup_markdown_now", {
    title,
    markdown,
    declaredGenre: declaredGenre ?? null,
  });
}

function browserFallbackCheckup(title: string, markdown: string): CheckupReport {
  const combined = title ? `${title}\n\n${markdown}` : markdown;
  const regex = /【(待补[：:][^】]*|示意[·・]待核[^】]*|待核对原文[^】]*)】/g;
  const placeholders: CheckupReport["placeholders"] = [];
  let match: RegExpExecArray | null;
  while ((match = regex.exec(combined)) !== null) {
    const raw = match[0];
    const inner = match[1];
    const before = combined.slice(0, match.index);
    const line = before.split("\n").length;
    placeholders.push({
      kind: inner.startsWith("待补") ? "missing_fact" : inner.startsWith("示意") ? "illustrative" : "verify_quote",
      raw,
      label: inner.replace(/^待补[：:]/, "").trim() || inner,
      line,
      startChar: match.index,
      endChar: match.index + raw.length,
    });
  }
  return {
    charCount: markdown.replace(/\s+/g, "").length,
    placeholders,
    findings: [],
    metrics: null,
    hardConflictCount: 0,
  };
}

// ── Skills Management ──

export async function listSkills(): Promise<SkillSummary[]> {
  if (!isDesktopRuntime()) {
    return [
      {
        id: "statutory-gongwen",
        name: "statutory-gongwen",
        description: "法定公文写作技能（通知、请示、报告、批复、函、纪要、决定等）",
        source: "builtin",
        hasScripts: false,
        fileCount: 1,
        rootPath: "skills/statutory-gongwen",
      },
    ];
  }
  return callKernel<SkillSummary[]>("list_skills");
}

export async function userSkillRoot(): Promise<string | null> {
  if (!isDesktopRuntime()) return null;
  return callKernel<string>("user_skill_root");
}

export async function skillLoadIssues(): Promise<string[]> {
  if (!isDesktopRuntime()) return [];
  return callKernel<string[]>("skill_load_issues");
}

export async function importSkillDir(sourceDir: string): Promise<SkillSummary> {
  return callKernel<SkillSummary>("import_skill_dir", { sourceDir });
}

export async function removeUserSkill(skillId: string): Promise<boolean> {
  return callKernel<boolean>("remove_user_skill", { skillId });
}

export async function reloadSkills(): Promise<SkillSummary[]> {
  if (!isDesktopRuntime()) return listSkills();
  return callKernel<SkillSummary[]>("reload_skills");
}

export async function openSkillsFolder(): Promise<void> {
  return callKernel<void>("open_skills_folder");
}

export async function pickDirectory(title?: string): Promise<string | null> {
  if (!isDesktopRuntime()) return null;
  return callKernel<string | null>("pick_directory", { title: title ?? null });
}

export async function openReferenceFolder(index: number): Promise<void> {
  return callKernel<void>("open_reference_folder", { index });
}

// ── Config & Providers ──

export async function loadAppConfig(): Promise<AppConfig> {
  if (!isDesktopRuntime()) return structuredClone(defaultAppConfig);
  return callKernel<AppConfig>("load_app_config");
}

export async function saveAppConfig(config: AppConfig): Promise<void> {
  if (!isDesktopRuntime()) return;
  return callKernel<void>("save_app_config", { config });
}

export async function listProviderProfiles(): Promise<ProviderProfile[]> {
  if (!isDesktopRuntime()) {
    return [
      {
        id: "deepseek",
        kind: "openai_compatible",
        displayName: "DeepSeek",
        baseUrl: "https://api.deepseek.com",
        model: "deepseek-chat",
        enabled: true,
        isLocal: false,
      },
      {
        id: "ollama",
        kind: "ollama",
        displayName: "Ollama 本地",
        baseUrl: "http://127.0.0.1:11434",
        model: "qwen3:8b",
        enabled: true,
        isLocal: true,
      },
    ];
  }
  return callKernel<ProviderProfile[]>("list_provider_profiles");
}

export async function saveProviderProfile(profile: ProviderProfileInput): Promise<ProviderProfile> {
  return callKernel<ProviderProfile>("save_provider_profile", { profile });
}

export async function setProviderSecret(providerId: string, secret: string): Promise<void> {
  return callKernel<void>("set_provider_secret", { providerId, secret });
}

export async function hasProviderSecret(providerId: string): Promise<boolean> {
  if (!isDesktopRuntime()) return false;
  return callKernel<boolean>("has_provider_secret", { providerId });
}

export async function deleteProviderSecret(providerId: string): Promise<boolean> {
  return callKernel<boolean>("delete_provider_secret", { providerId });
}

export async function testProviderConnection(providerId: string): Promise<ConnectionTestResult> {
  return callKernel<ConnectionTestResult>("test_provider_connection", { providerId });
}

export async function listProviderModels(providerId: string): Promise<string[]> {
  return callKernel<string[]>("list_provider_models", { providerId });
}

// ── Export & Update ──

export async function exportDocx(documentId: string): Promise<DocxExportResult> {
  return callKernel<DocxExportResult>("export_docx", { documentId });
}

export async function exportPdf(documentId: string): Promise<PdfExportResult> {
  return callKernel<PdfExportResult>("export_pdf", { documentId });
}

export async function exportCapabilities(): Promise<ExportCapabilities> {
  if (!isDesktopRuntime()) return { customTemplateConfigured: false };
  return callKernel<ExportCapabilities>("export_capabilities");
}

export async function saveDocxTemplate(bytes: Uint8Array): Promise<void> {
  return callKernel<void>("save_docx_template", { bytes: Array.from(bytes) });
}

export async function deleteDocxTemplate(): Promise<void> {
  return callKernel<void>("delete_docx_template");
}

export async function checkForUpdate(): Promise<UpdateCheckResult> {
  return callKernel<UpdateCheckResult>("check_for_update");
}

export async function applyUpdate(): Promise<void> {
  return callKernel<void>("apply_update");
}
