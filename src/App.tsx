import {
  Download,
  FilePlus2,
  FileUp,
  FolderOpen,
  History,
  Info,
  LockKeyhole,
  Moon,
  Printer,
  Save,
  Settings,
  ShieldAlert,
  Sun,
  SunMoon,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { DocumentCanvas } from "./features/canvas/DocumentCanvas";
import { ChatPanel } from "./features/chat/ChatPanel";
import { CheckupDrawer } from "./features/checkup/CheckupDrawer";
import { DocumentLibrary } from "./features/documents/DocumentLibrary";
import { VersionHistoryDialog } from "./features/documents/VersionHistoryDialog";
import { SettingsDialog, type SettingsTab } from "./features/settings/SettingsDialog";
import { DocumentInfoDialog } from "./features/workspace/DocumentInfoDialog";
import { createId } from "./lib/id";
import {
  agentSend,
  applyUpdate,
  backendVersion,
  checkupMarkdownNow,
  createEmptyDocument,
  defaultAppConfig,
  deleteDocument,
  exportDocx,
  exportPdf,
  importDocx,
  ipcErrorMessage,
  isDesktopRuntime,
  listDocuments,
  listProviderProfiles,
  listSkills,
  loadAppConfig,
  loadConversation,
  loadDocument,
  odocToMarkdownText,
  saveAppConfig,
  saveDocument,
} from "./lib/ipc";
import { printPreviewHtml } from "./lib/printPreview";
import type {
  AgentEvent,
  AppConfig,
  AppTheme,
  DocumentSummary,
  ProviderProfile,
  RestoreVersionResult,
  SkillSummary,
  ToolTrace,
  WritingMode,
} from "./lib/types";
import { useStudioStore } from "./store/studio";

function downloadBytes(filename: string, bytes: Uint8Array, mimeType: string) {
  const blob = new Blob([bytes], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const link = window.document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  URL.revokeObjectURL(url);
}

export function App() {
  const desktop = isDesktopRuntime();
  const document = useStudioStore((s) => s.document);
  const markdown = useStudioStore((s) => s.markdown);
  const declaredGenre = useStudioStore((s) => s.declaredGenre);
  const messages = useStudioStore((s) => s.messages);
  const references = useStudioStore((s) => s.references);
  const checkup = useStudioStore((s) => s.checkup);
  const theme = useStudioStore((s) => s.theme);
  const dirty = useStudioStore((s) => s.dirty);
  const savedAt = useStudioStore((s) => s.savedAt);

  const loadDocumentState = useStudioStore((s) => s.loadDocumentState);
  const applyAgentDraft = useStudioStore((s) => s.applyAgentDraft);
  const appendMessage = useStudioStore((s) => s.appendMessage);
  const setDeclaredGenre = useStudioStore((s) => s.setDeclaredGenre);
  const addReferences = useStudioStore((s) => s.addReferences);
  const removeReference = useStudioStore((s) => s.removeReference);
  const setCheckup = useStudioStore((s) => s.setCheckup);
  const setTheme = useStudioStore((s) => s.setTheme);
  const markSaved = useStudioStore((s) => s.markSaved);
  const updateSecurityLevel = useStudioStore((s) => s.updateSecurityLevel);

  const [runtime, setRuntime] = useState("连接内核中");
  const [config, setConfig] = useState<AppConfig>(defaultAppConfig);
  const [providers, setProviders] = useState<ProviderProfile[]>([]);
  const [providerId, setProviderId] = useState("");
  const [skills, setSkills] = useState<SkillSummary[]>([]);
  const [documents, setDocuments] = useState<DocumentSummary[]>([]);
  const [writingMode, setWritingMode] = useState<WritingMode>("outline_first");

  // Agent turn streaming state
  const [busy, setBusy] = useState(false);
  const [thinkingText, setThinkingText] = useState("");
  const [streamingText, setStreamingText] = useState("");
  const [liveTraces, setLiveTraces] = useState<ToolTrace[]>([]);
  const [chatError, setChatError] = useState<string | null>(null);

  // Dialogs & overlays
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("providers");
  const [libraryOpen, setLibraryOpen] = useState(false);
  const [libraryLoading, setLibraryLoading] = useState(false);
  const [infoOpen, setInfoOpen] = useState(false);
  const [checkupOpen, setCheckupOpen] = useState(false);
  const [historyTarget, setHistoryTarget] = useState<{ id: string; title: string } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const importInputRef = useRef<HTMLInputElement>(null);

  const hasDraft = Boolean(markdown.trim() || document.body.title.text.trim());
  const isLanding = messages.length === 0 && !hasDraft && !busy;

  // Apply theme attribute
  useEffect(() => {
    const root = window.document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.dataset.theme = theme;
  }, [theme]);

  // Auto-dismiss toast
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 3000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const refreshDocuments = useCallback(async () => {
    setLibraryLoading(true);
    try {
      setDocuments(await listDocuments(50));
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    } finally {
      setLibraryLoading(false);
    }
  }, []);

  // Boot kernel data
  useEffect(() => {
    backendVersion().then(setRuntime).catch(() => setRuntime("内核离线"));
    loadAppConfig()
      .then((loaded) => {
        setConfig(loaded);
        setTheme(loaded.theme);
        setWritingMode(loaded.writingMode);
      })
      .catch(() => {});
    listSkills().then(setSkills).catch(() => {});
    listProviderProfiles()
      .then((loaded) => {
        setProviders(loaded);
        setProviderId(
          loaded.find((p) => p.enabled)?.id ?? loaded[0]?.id ?? "",
        );
      })
      .catch(() => {});
    void refreshDocuments();
  }, [refreshDocuments, setTheme]);

  // Keep security level matched to local provider when Secret/Confidential
  useEffect(() => {
    const restricted =
      document.meta.securityLevel === "secret" || document.meta.securityLevel === "confidential";
    if (!restricted) return;
    const current = providers.find((p) => p.id === providerId);
    if (current?.isLocal && current.enabled) return;
    const local = providers.find((p) => p.enabled && p.isLocal);
    if (local) setProviderId(local.id);
  }, [document.meta.securityLevel, providerId, providers]);

  // Live debounced checkup whenever markdown or genre changes
  useEffect(() => {
    if (!markdown.trim()) {
      setCheckup(null);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      checkupMarkdownNow(document.body.title.text, markdown, declaredGenre)
        .then((report) => {
          if (active) setCheckup(report);
        })
        .catch(() => {});
    }, 260);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [document.body.title.text, markdown, declaredGenre, setCheckup]);

  const persistDocument = useCallback(
    async (stage: "user_save" | "autosave" | "export", quiet = false) => {
      const snapshot = useStudioStore.getState().document;
      setSaving(true);
      try {
        const res = await saveDocument(snapshot, stage);
        markSaved(res.savedAt);
        if (!quiet) setNotice("已保存到本地");
        void refreshDocuments();
      } catch (err) {
        if (!quiet) setNotice(ipcErrorMessage(err));
      } finally {
        setSaving(false);
      }
    },
    [markSaved, refreshDocuments],
  );

  // Autosave after editing pause
  useEffect(() => {
    if (!dirty || !config.autosaveEnabled || !hasDraft) return;
    const timer = window.setTimeout(() => void persistDocument("autosave", true), 1200);
    return () => window.clearTimeout(timer);
  }, [dirty, config.autosaveEnabled, hasDraft, document, persistDocument]);

  // Keyboard Ctrl+S
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void persistDocument("user_save");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [persistDocument]);

  async function handleNewDocument() {
    if (dirty && hasDraft && !window.confirm("当前文稿尚未保存，确定新建一篇吗？")) return;
    const empty = await createEmptyDocument();
    loadDocumentState(empty, "", [], null, null);
    setChatError(null);
    setNotice("已新建空白写作会话");
  }

  async function handleOpenDocument(id: string) {
    try {
      const [doc, conv] = await Promise.all([loadDocument(id), loadConversation(id)]);
      const md = await odocToMarkdownText(doc);
      loadDocumentState(doc, md, conv.messages, conv.declaredGenre, Date.now());
      setLibraryOpen(false);
      setChatError(null);
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    }
  }

  async function handleDeleteDocument(id: string) {
    if (!window.confirm("确定删除这篇文稿及其历史版本和对话记录吗？")) return;
    try {
      await deleteDocument(id);
      if (id === document.id) {
        const empty = await createEmptyDocument();
        loadDocumentState(empty, "", [], null, null);
      }
      await refreshDocuments();
      setNotice("文稿已删除");
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    }
  }

  async function handleImportDocx(file: File | null) {
    if (!file) return;
    try {
      const res = await importDocx(new Uint8Array(await file.arrayBuffer()));
      const md = await odocToMarkdownText(res.document);
      loadDocumentState(res.document, md, [], null, res.saved.savedAt);
      setNotice("已导入 DOCX，可直接对话改稿或排版导出");
      void refreshDocuments();
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    } finally {
      if (importInputRef.current) importInputRef.current.value = "";
    }
  }

  async function handleVersionRestored(result: RestoreVersionResult) {
    const md = await odocToMarkdownText(result.document);
    loadDocumentState(result.document, md, messages, declaredGenre, result.saved.savedAt);
    setHistoryTarget(null);
    setLibraryOpen(false);
    setNotice(`已恢复为版本 ${result.saved.versionSeq}`);
    void refreshDocuments();
  }

  async function handleSendMessage(userText: string) {
    if (busy || !userText.trim()) return;
    const selected = providers.find((p) => p.id === providerId && p.enabled);
    if (!selected) {
      setSettingsTab("providers");
      setSettingsOpen(true);
      setNotice("请先配置并启用一个模型服务");
      return;
    }

    setChatError(null);
    setBusy(true);
    setThinkingText("正在连接模型并分析需求…");
    setStreamingText("");
    setLiveTraces([]);

    const userMsg = {
      id: createId("msg"),
      role: "user" as const,
      content: userText,
      toolTraces: [],
      createdAt: Date.now(),
    };
    appendMessage(userMsg);

    try {
      // Ensure document exists in store before running agent
      const currentDoc = useStudioStore.getState().document;
      await saveDocument(currentDoc, "pre_agent");

      const outcome = await agentSend(
        {
          documentId: currentDoc.id,
          providerId: selected.id,
          message: userText,
          currentMarkdown: useStudioStore.getState().markdown,
          declaredGenre: useStudioStore.getState().declaredGenre,
          references: useStudioStore.getState().references,
          writingMode,
        },
        (event: AgentEvent) => {
          if (event.type === "thinking") {
            setThinkingText(event.message);
          } else if (event.type === "tool_started") {
            setThinkingText(event.summary);
            setLiveTraces((prev) => [
              ...prev,
              { toolName: event.tool_name, summary: event.summary, ok: false },
            ]);
          } else if (event.type === "tool_finished") {
            setLiveTraces((prev) => {
              const next = [...prev];
              for (let i = next.length - 1; i >= 0; i -= 1) {
                if (next[i].toolName === event.tool_name && !next[i].ok) {
                  next[i] = { toolName: event.tool_name, summary: event.summary, ok: event.ok };
                  return next;
                }
              }
              next.push({ toolName: event.tool_name, summary: event.summary, ok: event.ok });
              return next;
            });
          } else if (event.type === "text_delta") {
            setStreamingText((prev) => prev + event.content);
          } else if (event.type === "draft_updated") {
            applyAgentDraft(event.document, event.markdown, event.genre);
          } else if (event.type === "checkup_updated") {
            setCheckup(event.report);
          }
        },
      );

      if (outcome.draftUpdated) {
        applyAgentDraft(outcome.document, outcome.markdown, outcome.genre);
      }
      if (outcome.checkup) {
        setCheckup(outcome.checkup);
      }
      appendMessage({
        id: createId("msg"),
        role: "assistant",
        content: outcome.assistantMessage,
        toolTraces: outcome.toolTraces,
        createdAt: Date.now(),
      });
      void refreshDocuments();
    } catch (err) {
      setChatError(ipcErrorMessage(err));
    } finally {
      setBusy(false);
      setThinkingText("");
      setStreamingText("");
      setLiveTraces([]);
    }
  }

  function confirmPlaceholdersBeforeExport(): boolean {
    const count = checkup?.placeholders.length ?? 0;
    if (count === 0) return true;
    return window.confirm(
      `正文中还有 ${count} 处【待补】占位符尚未填写。\n秉笔不会锁死导出，是否仍直接导出当前版本？`,
    );
  }

  async function handleExportDocx() {
    if (!hasDraft) {
      setNotice("正文为空，还没有可导出的内容");
      return;
    }
    if (!confirmPlaceholdersBeforeExport()) {
      setCheckupOpen(true);
      return;
    }
    await persistDocument("export", true);
    const snapshot = useStudioStore.getState().document;
    const baseName = snapshot.body.title.text.trim() || "未命名公文";
    try {
      if (desktop) {
        const res = await exportDocx(snapshot.id);
        downloadBytes(
          `${baseName}.docx`,
          Uint8Array.from(res.bytes),
          "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        );
        setNotice(res.fallbackReason ?? (res.usedTemplate ? "已按机关红头模板导出 DOCX" : "已按 GB/T 9704 导出 DOCX"));
      } else {
        setNotice("浏览器预览不支持原生 DOCX 打包，请在桌面版导出");
      }
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    }
  }

  async function handleExportPdf() {
    if (!hasDraft) {
      setNotice("正文为空，还没有可导出的内容");
      return;
    }
    if (!confirmPlaceholdersBeforeExport()) {
      setCheckupOpen(true);
      return;
    }
    await persistDocument("export", true);
    const snapshot = useStudioStore.getState().document;
    const baseName = snapshot.body.title.text.trim() || "未命名公文";
    try {
      if (!desktop) {
        window.print();
        return;
      }
      const res = await exportPdf(snapshot.id);
      if (res.kind === "pdf") {
        downloadBytes(`${baseName}.pdf`, Uint8Array.from(res.bytes), "application/pdf");
        setNotice("已通过内置 Typst 引擎导出 PDF");
      } else {
        await printPreviewHtml(res.html);
        setNotice("已打开打印预览");
      }
    } catch (err) {
      setNotice(ipcErrorMessage(err));
    }
  }

  async function handleSaveConfig(next: AppConfig) {
    await saveAppConfig(next);
    setConfig(next);
    setTheme(next.theme);
    setWritingMode(next.writingMode);
    setNotice("设置已保存");
  }

  function handleCycleTheme() {
    const nextTheme: AppTheme = theme === "system" ? "light" : theme === "light" ? "dark" : "system";
    const nextConfig: AppConfig = { ...config, theme: nextTheme };
    setTheme(nextTheme);
    setConfig(nextConfig);
    void saveAppConfig(nextConfig).catch(() => {});
  }

  const cloudAllowed =
    document.meta.securityLevel === "public" || document.meta.securityLevel === "internal";
  const ThemeIcon = theme === "system" ? SunMoon : theme === "light" ? Sun : Moon;

  return (
    <div className="studio-shell">
      <header className="studio-header">
        <div className="header-left">
          <button
            type="button"
            className="brand-button"
            onClick={() => void handleNewDocument()}
            title="新建写作会话"
          >
            秉<span>笔</span>
          </button>
          <button type="button" className="header-btn" onClick={() => void handleNewDocument()} title="新建">
            <FilePlus2 size={15} />
            <span>新写作</span>
          </button>
          <button type="button" className="header-btn" onClick={() => setLibraryOpen(true)} title="历史文稿">
            <FolderOpen size={15} />
            <span>文稿</span>
          </button>
          <button
            type="button"
            className="header-btn"
            onClick={() => importInputRef.current?.click()}
            disabled={!desktop}
            title="导入已有 DOCX 改稿"
          >
            <FileUp size={15} />
            <span>导入</span>
          </button>
          <input
            ref={importInputRef}
            className="visually-hidden"
            type="file"
            accept=".docx"
            onChange={(e) => void handleImportDocx(e.target.files?.[0] ?? null)}
          />
        </div>

        <div className="header-right">
          {hasDraft && (
            <>
              <span className="save-indicator">
                {saving ? "保存中…" : dirty ? "未保存" : savedAt ? "已保存" : ""}
              </span>
              <button type="button" className="icon-button" onClick={() => void persistDocument("user_save")} title="保存（Ctrl+S）">
                <Save size={15} />
              </button>
              <button type="button" className="header-btn" onClick={() => setInfoOpen(true)} title="填写红头、发文字号、主送与落款（可选）">
                <Info size={14} />
                <span>红头/版记</span>
              </button>
              <button
                type="button"
                className="icon-button"
                onClick={() => setHistoryTarget({ id: document.id, title: document.body.title.text || "未命名公文" })}
                title="版本历史"
              >
                <History size={15} />
              </button>
              <button type="button" className="btn" onClick={() => void handleExportPdf()} title="导出 PDF">
                <Printer size={14} />
                <span>PDF</span>
              </button>
              <button type="button" className="btn primary" onClick={() => void handleExportDocx()} title="导出标准 GB/T 9704 Word 文档">
                <Download size={14} />
                <span>导出 Word</span>
              </button>
            </>
          )}

          <button type="button" className="icon-button" onClick={handleCycleTheme} title="切换亮/暗主题">
            <ThemeIcon size={15} />
          </button>
          <button
            type="button"
            className="header-btn"
            onClick={() => {
              setSettingsTab("skills");
              setSettingsOpen(true);
            }}
            title="模型、写作技能（Skills）与排版设置"
          >
            <Settings size={15} />
            <span>设置</span>
          </button>
        </div>
      </header>

      <main className={isLanding ? "studio-main is-landing" : "studio-main is-split"}>
        <ChatPanel
          isLanding={isLanding}
          desktop={desktop}
          messages={messages}
          busy={busy}
          thinkingText={thinkingText}
          streamingText={streamingText}
          liveTraces={liveTraces}
          hasDraft={hasDraft}
          error={chatError}
          providers={providers}
          providerId={providerId}
          onProviderChange={setProviderId}
          securityLevel={document.meta.securityLevel}
          onSecurityLevelChange={updateSecurityLevel}
          writingMode={writingMode}
          onWritingModeChange={(mode) => {
            setWritingMode(mode);
            const next = { ...config, writingMode: mode };
            setConfig(next);
            void saveAppConfig(next).catch(() => {});
          }}
          skills={skills}
          activeSkillIds={config.activeSkillIds}
          referenceFolders={config.referenceFolders}
          references={references}
          onAddReferences={addReferences}
          onRemoveReference={removeReference}
          recentDocuments={documents}
          onOpenRecent={(id) => void handleOpenDocument(id)}
          onOpenDocuments={() => setLibraryOpen(true)}
          onOpenSettings={(tab = "providers") => {
            setSettingsTab(tab);
            setSettingsOpen(true);
          }}
          onSend={(text) => void handleSendMessage(text)}
        />

        {!isLanding && (
          <DocumentCanvas
            checkup={checkup}
            onGenreChange={setDeclaredGenre}
            onOpenCheckup={() => setCheckupOpen(true)}
            onCopyPlainText={() => {
              const title = document.body.title.text.trim();
              const full = title ? `${title}\n\n${markdown}` : markdown;
              void navigator.clipboard?.writeText(full).then(() => setNotice("已复制全文到剪贴板"));
            }}
          />
        )}
      </main>

      <footer className="studio-statusbar">
        <span className={cloudAllowed ? "status-sec" : "status-sec is-local"}>
          {cloudAllowed ? <LockKeyhole size={12} /> : <ShieldAlert size={12} />}
          {cloudAllowed ? "云端/本地模型可用" : "涉密保护 · 仅限本地模型"}
        </span>
        <span className="status-spacer" />
        <span>已加载 {skills.length} 个 Skill</span>
        {config.referenceFolders.length > 0 && (
          <>
            <span>·</span>
            <span>{config.referenceFolders.length} 个参考目录</span>
          </>
        )}
        <span>·</span>
        <span>{runtime}</span>
      </footer>

      <CheckupDrawer
        open={checkupOpen}
        report={checkup}
        busy={busy}
        onClose={() => setCheckupOpen(false)}
        onAskAiOptimize={(instruction) => void handleSendMessage(instruction)}
      />

      <DocumentInfoDialog open={infoOpen} onClose={() => setInfoOpen(false)} />

      <DocumentLibrary
        open={libraryOpen}
        documents={documents}
        currentDocumentId={document.id}
        loading={libraryLoading}
        onClose={() => setLibraryOpen(false)}
        onRefresh={() => void refreshDocuments()}
        onOpen={(id) => void handleOpenDocument(id)}
        onHistory={(id, title) => setHistoryTarget({ id, title })}
        onDelete={(id) => void handleDeleteDocument(id)}
      />

      <VersionHistoryDialog
        open={historyTarget !== null}
        documentId={historyTarget?.id ?? null}
        title={historyTarget?.title ?? ""}
        onClose={() => setHistoryTarget(null)}
        onRestored={(res) => void handleVersionRestored(res)}
      />

      <SettingsDialog
        open={settingsOpen}
        initialTab={settingsTab}
        config={config}
        onClose={async () => {
          setSettingsOpen(false);
          const loaded = await listProviderProfiles().catch(() => providers);
          setProviders(loaded);
          setProviderId((cur) => (loaded.some((p) => p.id === cur && p.enabled) ? cur : loaded.find((p) => p.enabled)?.id ?? ""));
        }}
        onSaveConfig={handleSaveConfig}
        onSkillsChanged={setSkills}
        onInstallUpdate={async () => {
          await applyUpdate();
        }}
      />

      {notice && <div className="toast" role="status">{notice}</div>}
    </div>
  );
}

export default App;
