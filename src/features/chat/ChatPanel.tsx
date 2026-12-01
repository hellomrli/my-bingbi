import {
  ArrowUp,
  Check,
  CheckCircle2,
  ChevronDown,
  Clock3,
  FileText,
  FileUp,
  FolderOpen,
  LoaderCircle,
  Paperclip,
  Settings2,
  Sparkles,
  Wrench,
  X,
  AlertCircle,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { createId } from "../../lib/id";
import { ipcErrorMessage, readDroppedReference } from "../../lib/ipc";
import { extractUploadedFileText, uploadAccept } from "../../lib/referenceFiles";
import {
  DOCUMENT_TYPE_LABELS,
  SECURITY_LABELS,
  type ConversationMessage,
  type DocumentSummary,
  type ProviderProfile,
  type ReferenceAttachment,
  type SecurityLevel,
  type SkillSummary,
  type ToolTrace,
  type WritingMode,
} from "../../lib/types";

interface ChatPanelProps {
  /** True when the user has neither sent a message nor generated a draft yet. */
  isLanding: boolean;
  desktop: boolean;
  messages: ConversationMessage[];
  busy: boolean;
  thinkingText: string;
  streamingText: string;
  liveTraces: ToolTrace[];
  hasDraft: boolean;
  error: string | null;
  providers: ProviderProfile[];
  providerId: string;
  onProviderChange: (id: string) => void;
  securityLevel: SecurityLevel;
  onSecurityLevelChange: (level: SecurityLevel) => void;
  writingMode: WritingMode;
  onWritingModeChange: (mode: WritingMode) => void;
  skills: SkillSummary[];
  activeSkillIds: string[];
  referenceFolders: string[];
  references: ReferenceAttachment[];
  onAddReferences: (items: ReferenceAttachment[]) => void;
  onRemoveReference: (id: string) => void;
  recentDocuments: DocumentSummary[];
  onOpenRecent: (id: string) => void;
  onOpenDocuments: () => void;
  onOpenSettings: (tab?: "providers" | "skills" | "general") => void;
  onSend: (text: string) => void;
}

const STARTER_PROMPTS = [
  {
    label: "调研报告",
    text: "帮我起草一篇关于本市制造业“人工智能+”应用情况的调研报告，客观反映头部带动与县域落差，提出可落地的政策建议。",
  },
  {
    label: "千字党建经验",
    text: "写一篇 1100 字左右的社区党建经验材料，主题是错时服务和党员亮身份破解上班族办事难，带具体场面和群众原话。",
  },
  {
    label: "工作方案",
    text: "起草一份电动自行车充停设施补建和安全隐患整治攻坚工作方案，明确工作目标、排查整治任务和部门分工。",
  },
  {
    label: "法定通知",
    text: "给各乡镇人民政府拟一份防汛检查通知，下周起重点检查值班值守和防汛物资储备，具体时间地点用待补占位。",
  },
];

export function ChatPanel({
  isLanding,
  desktop,
  messages,
  busy,
  thinkingText,
  streamingText,
  liveTraces,
  hasDraft,
  error,
  providers,
  providerId,
  onProviderChange,
  securityLevel,
  onSecurityLevelChange,
  writingMode,
  onWritingModeChange,
  skills,
  activeSkillIds,
  referenceFolders,
  references,
  onAddReferences,
  onRemoveReference,
  recentDocuments,
  onOpenRecent,
  onOpenDocuments,
  onOpenSettings,
  onSend,
}: ChatPanelProps) {
  const [input, setInput] = useState("");
  const [dragActive, setDragActive] = useState(false);
  const [uploadBusy, setUploadBusy] = useState(false);
  const [uploadNotice, setUploadNotice] = useState<{ text: string; error: boolean } | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const busyRef = useRef(busy);
  busyRef.current = busy;

  const restricted = securityLevel === "secret" || securityLevel === "confidential";
  const availableProviders = providers.filter((p) => p.enabled && (!restricted || p.isLocal));
  const selectedProvider = availableProviders.find((p) => p.id === providerId) ?? availableProviders[0];
  const enabledSkills = activeSkillIds.length === 0
    ? skills
    : skills.filter((s) => activeSkillIds.includes(s.id));
  const canSend = desktop && Boolean(selectedProvider) && Boolean(input.trim()) && !busy;

  // Scroll chat smoothly to the latest message or token.
  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }, [messages.length, streamingText, liveTraces.length, busy]);

  async function addFiles(files: File[]) {
    if (files.length === 0 || uploadBusy || busy) return;
    setUploadBusy(true);
    setUploadNotice(null);
    const loaded: ReferenceAttachment[] = [];
    let lastError: string | null = null;
    try {
      for (const file of files) {
        try {
          const content = await extractUploadedFileText(file, desktop);
          if (!content.trim()) {
            lastError = `${file.name} 没有可提取的文字。`;
            continue;
          }
          loaded.push({ id: createId("ref"), label: file.name, content });
        } catch (err) {
          lastError = err instanceof Error ? err.message : "参考材料读取失败";
        }
      }
      if (loaded.length > 0) {
        onAddReferences(loaded);
        setUploadNotice({ text: `已添加 ${loaded.length} 份参考材料`, error: false });
      }
      if (lastError) setUploadNotice({ text: lastError, error: true });
    } finally {
      setUploadBusy(false);
    }
  }

  const dropHandlerRef = useRef<(paths: string[]) => void>(() => {});
  dropHandlerRef.current = async (paths: string[]) => {
    if (paths.length === 0 || uploadBusy || busyRef.current) return;
    setUploadBusy(true);
    setUploadNotice(null);
    const loaded: ReferenceAttachment[] = [];
    let lastError: string | null = null;
    try {
      for (const path of paths) {
        try {
          const dropped = await readDroppedReference(path);
          loaded.push({ id: createId("ref"), label: dropped.fileName, content: dropped.text });
        } catch (err) {
          lastError = ipcErrorMessage(err);
        }
      }
      if (loaded.length > 0) {
        onAddReferences(loaded);
        setUploadNotice({ text: `已拖入 ${loaded.length} 份参考材料`, error: false });
      }
      if (lastError) setUploadNotice({ text: lastError, error: true });
    } finally {
      setUploadBusy(false);
    }
  };

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          if (disposed) return;
          const payload = event.payload;
          if (payload.type === "enter" || payload.type === "over") {
            if (!busyRef.current) setDragActive(true);
          } else if (payload.type === "leave") {
            setDragActive(false);
          } else if (payload.type === "drop") {
            setDragActive(false);
            dropHandlerRef.current(payload.paths);
          }
        })
        .then((stop) => {
          if (disposed) stop();
          else unlisten = stop;
        })
        .catch(() => {});
    } catch {
      // Browser preview without Tauri webview.
    }
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [desktop]);

  function submitCurrent() {
    const trimmed = input.trim();
    if (!trimmed || !canSend) return;
    setInput("");
    setUploadNotice(null);
    onSend(trimmed);
  }

  const lastMessage = messages[messages.length - 1];
  const showOutlineConfirmButton =
    !busy && !hasDraft && lastMessage?.role === "assistant" && lastMessage.content.trim().length > 0;

  const composerBox = (
    <div
      className={dragActive ? "composer-box is-dragging" : "composer-box"}
      onDragOver={(event) => {
        event.preventDefault();
        if (!busy && !uploadBusy) setDragActive(true);
      }}
      onDragLeave={() => setDragActive(false)}
      onDrop={(event) => {
        event.preventDefault();
        setDragActive(false);
        void addFiles(Array.from(event.dataTransfer.files));
      }}
    >
      <input
        ref={fileInputRef}
        className="visually-hidden"
        type="file"
        multiple
        accept={uploadAccept()}
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          void addFiles(files);
        }}
      />

      {references.length > 0 && (
        <div className="ref-chip-list" aria-label="已附带的参考材料">
          {references.map((ref) => (
            <span className="ref-chip" key={ref.id}>
              <FileText size={12} />
              <span title={ref.label}>{ref.label}</span>
              <small>{ref.content.length.toLocaleString("zh-CN")}字</small>
              <button
                type="button"
                className="ref-chip-remove"
                onClick={() => onRemoveReference(ref.id)}
                disabled={busy}
                aria-label={`移除 ${ref.label}`}
              >
                <X size={11} />
              </button>
            </span>
          ))}
        </div>
      )}

      <textarea
        className="composer-textarea"
        rows={isLanding ? 5 : 3}
        value={input}
        onChange={(event) => setInput(event.target.value)}
        placeholder={
          isLanding
            ? "直接说出你想写什么公文，或把参考文件（PDF / Word / WPS / OFD / Excel）拖到这里…"
            : "继续提修改意见，例如：第三段加上具体事例、压缩到 1100 字、或者补上主送机关…"
        }
        onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
            event.preventDefault();
            submitCurrent();
          }
        }}
        disabled={busy}
      />

      <div className="composer-toolbar">
        <div className="composer-controls">
          <button
            type="button"
            className="tool-pill"
            onClick={() => fileInputRef.current?.click()}
            disabled={busy || uploadBusy}
            title="附带参考文件（支持 PDF / OFD / DOC / DOCX / XLSX / WPS / TXT / MD）"
          >
            {uploadBusy ? <LoaderCircle size={13} className="is-spinning" /> : <Paperclip size={13} />}
            <span>参考材料</span>
          </button>

          <div className="mode-switch" role="group" aria-label="写作节奏">
            <button
              type="button"
              className={writingMode === "outline_first" ? "is-active" : ""}
              onClick={() => onWritingModeChange("outline_first")}
              disabled={busy}
              title="先给出标题和分层骨架，确认后再展开正文（推荐，贴合 lieflat-gongwen）"
            >
              先出骨架
            </button>
            <button
              type="button"
              className={writingMode === "direct" ? "is-active" : ""}
              onClick={() => onWritingModeChange("direct")}
              disabled={busy}
              title="直接生成完整公文正文"
            >
              直接成稿
            </button>
          </div>

          <select
            className="compact-select"
            aria-label="密级"
            value={securityLevel}
            onChange={(event) => onSecurityLevelChange(event.target.value as SecurityLevel)}
            disabled={busy}
          >
            {Object.entries(SECURITY_LABELS).map(([val, label]) => (
              <option key={val} value={val}>{label}</option>
            ))}
          </select>

          {availableProviders.length > 0 ? (
            <select
              className="compact-select"
              aria-label="模型服务"
              value={selectedProvider?.id ?? ""}
              onChange={(event) => onProviderChange(event.target.value)}
              disabled={busy}
            >
              {availableProviders.map((provider) => (
                <option key={provider.id} value={provider.id}>{provider.displayName}</option>
              ))}
            </select>
          ) : (
            <button
              type="button"
              className="tool-pill is-warn"
              onClick={() => onOpenSettings("providers")}
            >
              <Settings2 size={13} />
              配置模型
            </button>
          )}
        </div>

        <button
          type="button"
          className="send-button"
          onClick={submitCurrent}
          disabled={!canSend}
          title={
            !desktop
              ? "桌面版可用"
              : !selectedProvider
                ? "请先在设置中配置模型服务"
                : "发送（Ctrl / ⌘ + Enter）"
          }
        >
          {busy ? <LoaderCircle size={15} className="is-spinning" /> : <ArrowUp size={15} />}
          <span>{busy ? "写作中" : "发送"}</span>
        </button>
      </div>
    </div>
  );

  if (isLanding) {
    const recent = recentDocuments.slice(0, 4);
    const hasLieflat = skills.some((s) => s.id.includes("lieflat"));
    return (
      <div className="landing-stage">
        <div className="landing-inner">
          <div className="landing-hero">
            <span className="hero-eyebrow">秉笔 2.0 · SKILL.md 驱动公文写作台</span>
            <h1>说出需求，直接成稿</h1>
            <p>
              原生兼容 <code>SKILL.md</code> 写作技能（支持 <strong>lieflat-gongwen</strong> 与内置法定公文规范），
              支持拖拽参考材料、对话改稿与 GB/T 9704 一键导出 Word / PDF。
            </p>
          </div>

          {composerBox}

          <div className="landing-meta-bar">
            <div className="active-skills-row">
              <span className="meta-label">已激活技能：</span>
              {enabledSkills.map((skill) => (
                <button
                  type="button"
                  key={skill.id}
                  className="skill-badge"
                  onClick={() => onOpenSettings("skills")}
                  title={skill.description}
                >
                  <Sparkles size={11} />
                  {skill.name}
                </button>
              ))}
              {!hasLieflat && (
                <button
                  type="button"
                  className="skill-badge is-cta"
                  onClick={() => onOpenSettings("skills")}
                >
                  + 导入 lieflat-gongwen 技能
                </button>
              )}
              <button
                type="button"
                className="skill-badge"
                onClick={() => onOpenSettings("skills")}
                title={
                  referenceFolders.length > 0
                    ? `已挂载 ${referenceFolders.length} 个本地参考资料目录：${referenceFolders.join("；")}`
                    : "挂载本机参考资料目录，让 AI 写稿时按需检索"
                }
              >
                <FolderOpen size={11} />
                {referenceFolders.length > 0
                  ? `${referenceFolders.length} 个本地参考目录`
                  : "+ 挂载参考目录"}
              </button>
            </div>
            <span className="shortcut-hint">Ctrl / ⌘ + Enter 发送 · 拖拽文件直接作为参考</span>
          </div>

          {uploadNotice && (
            <div className={uploadNotice.error ? "inline-banner is-error" : "inline-banner"}>
              <FileUp size={14} /> {uploadNotice.text}
            </div>
          )}
          {error && (
            <div className="inline-banner is-error" role="alert">
              <AlertCircle size={14} /> {error}
            </div>
          )}

          <div className="starter-grid">
            {STARTER_PROMPTS.map((item) => (
              <button
                type="button"
                key={item.label}
                className="starter-card"
                onClick={() => setInput(item.text)}
                disabled={busy}
              >
                <strong>{item.label}</strong>
                <span>{item.text}</span>
              </button>
            ))}
          </div>

          {recent.length > 0 && (
            <section className="recent-block">
              <div className="recent-head">
                <span>最近文稿</span>
                <button type="button" className="text-link" onClick={onOpenDocuments}>
                  全部文稿 <FolderOpen size={13} />
                </button>
              </div>
              <div className="recent-cards">
                {recent.map((doc) => (
                  <button
                    type="button"
                    key={doc.id}
                    className="recent-item"
                    onClick={() => onOpenRecent(doc.id)}
                  >
                    <span className="recent-tag">{DOCUMENT_TYPE_LABELS[doc.docType]}</span>
                    <strong>{doc.title || "未命名公文"}</strong>
                    <small>
                      <Clock3 size={11} />
                      {new Date(doc.updatedAt).toLocaleDateString("zh-CN", { month: "2-digit", day: "2-digit" })}
                      {" · "}
                      {doc.versionCount} 版
                    </small>
                  </button>
                ))}
              </div>
            </section>
          )}
        </div>
      </div>
    );
  }

  return (
    <aside className="chat-pane" aria-label="写作对话">
      <div className="chat-messages">
        {messages.map((msg) => (
          <div className={msg.role === "user" ? "chat-bubble is-user" : "chat-bubble is-assistant"} key={msg.id}>
            {msg.toolTraces.length > 0 && (
              <details className="trace-group">
                <summary>
                  <Wrench size={12} />
                  <span>已执行 {msg.toolTraces.length} 项技能/校验动作</span>
                  <ChevronDown size={12} />
                </summary>
                <ul>
                  {msg.toolTraces.map((trace, idx) => (
                    <li key={`${trace.toolName}-${idx}`} className={trace.ok ? "is-ok" : "is-fail"}>
                      {trace.ok ? <CheckCircle2 size={12} /> : <AlertCircle size={12} />}
                      <span>{trace.summary}</span>
                    </li>
                  ))}
                </ul>
              </details>
            )}
            <div className="bubble-body">{msg.content}</div>
          </div>
        ))}

        {busy && (
          <div className="chat-bubble is-assistant is-streaming">
            <div className="live-status">
              <LoaderCircle size={13} className="is-spinning" />
              <span>{thinkingText || "正在处理…"}</span>
            </div>
            {liveTraces.length > 0 && (
              <ul className="live-trace-list">
                {liveTraces.map((trace, idx) => (
                  <li key={`${trace.toolName}-${idx}`} className={trace.ok ? "is-ok" : "is-fail"}>
                    {trace.ok ? <CheckCircle2 size={12} /> : <LoaderCircle size={12} className="is-spinning" />}
                    <span>{trace.summary}</span>
                  </li>
                ))}
              </ul>
            )}
            {streamingText && <div className="bubble-body">{streamingText}</div>}
          </div>
        )}

        {showOutlineConfirmButton && (
          <div className="quick-action-bar">
            <button
              type="button"
              className="btn primary"
              onClick={() => onSend("骨架确认无误，请按此骨架写出完整公文正文并跑参数自检。")}
            >
              <Check size={14} />
              确认骨架，开始成稿
            </button>
          </div>
        )}

        {error && (
          <div className="inline-banner is-error" role="alert">
            <AlertCircle size={14} /> {error}
          </div>
        )}
        <div ref={messagesEndRef} />
      </div>

      <div className="chat-composer-wrap">
        {uploadNotice && (
          <div className={uploadNotice.error ? "inline-banner is-error" : "inline-banner"}>
            {uploadNotice.text}
          </div>
        )}
        {composerBox}
      </div>
    </aside>
  );
}
