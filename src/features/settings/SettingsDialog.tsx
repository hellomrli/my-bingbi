import {
  Check,
  Download,
  Eye,
  EyeOff,
  FileUp,
  FolderInput,
  FolderOpen,
  KeyRound,
  LoaderCircle,
  Plus,
  RefreshCw,
  ServerCog,
  ShieldAlert,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { useModal } from "../../hooks/useModal";
import { probeGbFonts, type FontProbe } from "../../lib/fonts";
import {
  checkForUpdate,
  deleteDocxTemplate,
  deleteProviderSecret,
  exportCapabilities,
  hasProviderSecret,
  importSkillDir,
  ipcErrorMessage,
  isDesktopRuntime,
  listProviderModels,
  listProviderProfiles,
  listSkills,
  openReferenceFolder,
  openSkillsFolder,
  pickDirectory,
  reloadSkills,
  removeUserSkill,
  saveDocxTemplate,
  saveProviderProfile,
  setProviderSecret,
  skillLoadIssues,
  testProviderConnection,
  userSkillRoot,
} from "../../lib/ipc";
import { PROVIDER_PRESETS, providerPresetInput } from "../../lib/providerPresets";
import type {
  AppConfig,
  AppTheme,
  ProviderKind,
  ProviderProfile,
  ProviderProfileInput,
  SkillSummary,
  UpdateCheckResult,
  WritingMode,
} from "../../lib/types";

export type SettingsTab = "providers" | "skills" | "general";

interface SettingsDialogProps {
  open: boolean;
  initialTab?: SettingsTab;
  config: AppConfig;
  onClose: () => void;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onSkillsChanged: (skills: SkillSummary[]) => void;
  onInstallUpdate: () => Promise<void>;
}

const THEME_OPTIONS: Array<{ value: AppTheme; label: string }> = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "亮色" },
  { value: "dark", label: "暗色" },
];

const MODE_OPTIONS: Array<{ value: WritingMode; label: string }> = [
  { value: "outline_first", label: "先出骨架再成稿" },
  { value: "direct", label: "直接成稿" },
];

const PROVIDER_KIND_OPTIONS: Array<{ value: ProviderKind; label: string }> = [
  { value: "openai_compatible", label: "OpenAI 兼容" },
  { value: "anthropic", label: "Anthropic (Claude)" },
  { value: "ollama", label: "Ollama 本地" },
];

const FONT_FIELDS = ["仿宋_GB2312", "楷体_GB2312", "方正小标宋简体"];

function newProviderDraft(): ProviderProfileInput {
  return {
    id: "",
    kind: "openai_compatible",
    displayName: "",
    baseUrl: "https://api.example.com/v1",
    model: "",
    enabled: true,
  };
}

function toInput(profile: ProviderProfile): ProviderProfileInput {
  const { isLocal: _ignored, ...rest } = profile;
  return rest;
}

export function SettingsDialog({
  open,
  initialTab = "providers",
  config,
  onClose,
  onSaveConfig,
  onSkillsChanged,
  onInstallUpdate,
}: SettingsDialogProps) {
  const desktop = isDesktopRuntime();
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [draft, setDraft] = useState<AppConfig>(config);
  const [saving, setSaving] = useState(false);

  // Providers state
  const [profiles, setProfiles] = useState<ProviderProfile[]>([]);
  const [providerDraft, setProviderDraft] = useState<ProviderProfileInput | null>(null);
  const [creatingProvider, setCreatingProvider] = useState(false);
  const [providerBusy, setProviderBusy] = useState(false);
  const [providerMsg, setProviderMsg] = useState<string | null>(null);
  const [presetNote, setPresetNote] = useState<string | null>(null);
  const [secret, setSecret] = useState("");
  const [showSecret, setShowSecret] = useState(false);
  const [secretExists, setSecretExists] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const [sniffing, setSniffing] = useState(false);

  // Skills state
  const [skills, setSkills] = useState<SkillSummary[]>([]);
  const [skillRoot, setSkillRoot] = useState<string | null>(null);
  const [skillIssues, setSkillIssues] = useState<string[]>([]);
  const [importPath, setImportPath] = useState("");
  const [skillBusy, setSkillBusy] = useState(false);
  const [skillMsg, setSkillMsg] = useState<{ text: string; error: boolean } | null>(null);

  // Export & update state
  const [templateConfigured, setTemplateConfigured] = useState(false);
  const [templateMsg, setTemplateMsg] = useState<string | null>(null);
  const [fontProbe, setFontProbe] = useState<FontProbe | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [updateMsg, setUpdateMsg] = useState<string | null>(null);

  const sectionRef = useModal<HTMLElement>(open, onClose);
  const selectedProfile = useMemo(
    () => profiles.find((p) => p.id === providerDraft?.id) ?? null,
    [profiles, providerDraft?.id],
  );

  useEffect(() => {
    if (!open) return;
    setTab(initialTab);
    setDraft(structuredClone(config));
    setFontProbe(probeGbFonts());
    setProviderMsg(null);
    setSkillMsg(null);

    listProviderProfiles()
      .then((loaded) => {
        setProfiles(loaded);
        const first = loaded.find((p) => p.enabled) ?? loaded[0];
        setProviderDraft(first ? toInput(first) : newProviderDraft());
        setCreatingProvider(!first);
      })
      .catch((err) => setProviderMsg(ipcErrorMessage(err)));

    listSkills().then(setSkills).catch(() => {});
    userSkillRoot().then(setSkillRoot).catch(() => setSkillRoot(null));
    skillLoadIssues().then(setSkillIssues).catch(() => setSkillIssues([]));
    exportCapabilities().then((caps) => setTemplateConfigured(caps.customTemplateConfigured)).catch(() => {});
  }, [open, initialTab, config]);

  useEffect(() => {
    if (!open || !desktop || creatingProvider || !selectedProfile) {
      setSecretExists(false);
      return;
    }
    hasProviderSecret(selectedProfile.id).then(setSecretExists).catch(() => setSecretExists(false));
  }, [open, desktop, creatingProvider, selectedProfile]);

  if (!open) return null;

  // ── Provider handlers ──

  function selectProvider(id: string) {
    const found = profiles.find((p) => p.id === id);
    if (!found) return;
    setProviderDraft(toInput(found));
    setCreatingProvider(false);
    setProviderMsg(null);
    setPresetNote(null);
    setSecret("");
    setModels([]);
  }

  function applyPreset(presetId: string) {
    const preset = PROVIDER_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    setProviderDraft(providerPresetInput(preset, profiles.map((p) => p.id)));
    setCreatingProvider(true);
    setPresetNote(`${preset.note} 填入 API Key 后点击「保存并测试」即可。`);
    setProviderMsg(null);
    setSecret("");
    setSecretExists(false);
  }

  async function persistProvider(): Promise<ProviderProfile | null> {
    if (!providerDraft) return null;
    const saved = await saveProviderProfile(providerDraft);
    setProfiles((prev) => {
      const next = prev.filter((p) => p.id !== saved.id);
      next.push(saved);
      return next.sort((a, b) => a.displayName.localeCompare(b.displayName, "zh-CN"));
    });
    setProviderDraft(toInput(saved));
    setCreatingProvider(false);
    if (secret.trim()) {
      await setProviderSecret(saved.id, secret.trim());
      setSecret("");
      setSecretExists(true);
    }
    return saved;
  }

  async function handleSaveProvider(event: FormEvent) {
    event.preventDefault();
    setProviderBusy(true);
    setProviderMsg(null);
    try {
      await persistProvider();
      setProviderMsg("模型服务配置已保存");
    } catch (err) {
      setProviderMsg(ipcErrorMessage(err));
    } finally {
      setProviderBusy(false);
    }
  }

  async function handleTestProvider() {
    setProviderBusy(true);
    setProviderMsg(null);
    try {
      const saved = await persistProvider();
      if (!saved) return;
      const res = await testProviderConnection(saved.id);
      setProviderMsg(`连接成功 · ${res.latencyMs} ms · ${res.model}`);
    } catch (err) {
      setProviderMsg(ipcErrorMessage(err));
    } finally {
      setProviderBusy(false);
    }
  }

  async function handleSniffModels() {
    if (!desktop || !providerDraft) return;
    setSniffing(true);
    try {
      const saved = await persistProvider();
      if (!saved) return;
      const list = await listProviderModels(saved.id);
      setModels(list);
      setProviderMsg(list.length > 0 ? `发现 ${list.length} 个可用模型` : "上游未返回模型列表");
    } catch (err) {
      setProviderMsg(ipcErrorMessage(err));
    } finally {
      setSniffing(false);
    }
  }

  // ── Skill handlers ──

  function isSkillEnabled(id: string): boolean {
    return draft.activeSkillIds.length === 0 || draft.activeSkillIds.includes(id);
  }

  function toggleSkill(id: string) {
    const allIds = skills.map((s) => s.id);
    const current = draft.activeSkillIds.length === 0 ? allIds : draft.activeSkillIds;
    const next = current.includes(id)
      ? current.filter((item) => item !== id)
      : [...current, id];
    // Keep empty array meaning "all enabled" when every skill is checked.
    const normalized = next.length === allIds.length ? [] : next;
    setDraft({ ...draft, activeSkillIds: normalized });
  }

  async function importSkillFromPath(sourceDir: string) {
    const trimmed = sourceDir.trim();
    if (!trimmed) return;
    setSkillBusy(true);
    setSkillMsg(null);
    try {
      const imported = await importSkillDir(trimmed);
      const updated = await listSkills();
      setSkills(updated);
      onSkillsChanged(updated);
      setImportPath("");
      setSkillMsg({ text: `已导入技能「${imported.name}」（${imported.fileCount} 个文件），立即生效！`, error: false });
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    } finally {
      setSkillBusy(false);
    }
  }

  async function handleImportSkill() {
    await importSkillFromPath(importPath);
  }

  async function handlePickAndImportSkill() {
    if (!desktop || skillBusy) return;
    try {
      const picked = await pickDirectory("选择含 SKILL.md 的技能文件夹（如 lieflat-gongwen）");
      if (picked) {
        await importSkillFromPath(picked);
      }
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    }
  }

  async function handleAddReferenceFolder() {
    if (!desktop || saving) return;
    try {
      const picked = await pickDirectory("选择本机公文/材料参考资料目录");
      if (!picked) return;
      const trimmed = picked.trim();
      if (!trimmed) return;
      if (draft.referenceFolders.includes(trimmed)) {
        setSkillMsg({ text: "该参考资料目录已在列表中。", error: false });
        return;
      }
      const next: AppConfig = {
        ...draft,
        referenceFolders: [...draft.referenceFolders, trimmed],
      };
      setDraft(next);
      await onSaveConfig(next);
      setSkillMsg({ text: `已挂载本地参考目录：${trimmed}`, error: false });
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    }
  }

  async function handleRemoveReferenceFolder(index: number) {
    const next: AppConfig = {
      ...draft,
      referenceFolders: draft.referenceFolders.filter((_, idx) => idx !== index),
    };
    setDraft(next);
    try {
      await onSaveConfig(next);
      setSkillMsg({ text: "已移除该本地参考目录。", error: false });
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    }
  }

  async function handleReloadSkills() {
    setSkillBusy(true);
    setSkillMsg(null);
    try {
      const updated = await reloadSkills();
      setSkills(updated);
      onSkillsChanged(updated);
      setSkillIssues(await skillLoadIssues());
      setSkillMsg({ text: `已刷新，当前共加载 ${updated.length} 个技能。`, error: false });
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    } finally {
      setSkillBusy(false);
    }
  }

  async function handleRemoveSkill(skillId: string) {
    if (!window.confirm(`确定移除用户技能「${skillId}」吗？`)) return;
    setSkillBusy(true);
    try {
      await removeUserSkill(skillId);
      const updated = await listSkills();
      setSkills(updated);
      onSkillsChanged(updated);
      setSkillMsg({ text: `已移除技能「${skillId}」。`, error: false });
    } catch (err) {
      setSkillMsg({ text: ipcErrorMessage(err), error: true });
    } finally {
      setSkillBusy(false);
    }
  }

  // ── General / Config save ──

  async function handleSaveSettings(event?: FormEvent) {
    event?.preventDefault();
    setSaving(true);
    try {
      await onSaveConfig(draft);
      setSkillMsg({ text: "设置已保存", error: false });
    } finally {
      setSaving(false);
    }
  }

  async function handleUploadTemplate(file: File | null) {
    if (!file) return;
    try {
      await saveDocxTemplate(new Uint8Array(await file.arrayBuffer()));
      setTemplateConfigured(true);
      setTemplateMsg("机关红头 DOCX 模板已保存");
    } catch (err) {
      setTemplateMsg(ipcErrorMessage(err));
    }
  }

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <section ref={sectionRef} tabIndex={-1} className="modal settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title">
        <header className="modal-header">
          <div>
            <h2 id="settings-title">设置</h2>
            <span>模型服务 · SKILL.md 写作技能 · 排版导出</span>
          </div>
          <button className="icon-button" type="button" onClick={onClose} aria-label="关闭设置">
            <X size={17} />
          </button>
        </header>

        <div className="settings-layout">
          <nav className="settings-tabs" aria-label="设置分类">
            <button type="button" className={tab === "providers" ? "is-active" : ""} onClick={() => setTab("providers")}>
              模型服务
            </button>
            <button type="button" className={tab === "skills" ? "is-active" : ""} onClick={() => setTab("skills")}>
              技能与参考
            </button>
            <button type="button" className={tab === "general" ? "is-active" : ""} onClick={() => setTab("general")}>
              排版与常规
            </button>
          </nav>

          {tab === "providers" && (
            <form className="settings-form" onSubmit={handleSaveProvider}>
              <div className="field-row">
                <label className="field">
                  <span>快速预设</span>
                  <select value="" onChange={(event) => applyPreset(event.target.value)} disabled={providerBusy}>
                    <option value="">选择常用服务自动填地址…</option>
                    <optgroup label="云端模型">
                      {PROVIDER_PRESETS.filter((p) => p.group === "cloud").map((p) => (
                        <option key={p.id} value={p.id}>{p.displayName}</option>
                      ))}
                    </optgroup>
                    <optgroup label="本地模型">
                      {PROVIDER_PRESETS.filter((p) => p.group === "local").map((p) => (
                        <option key={p.id} value={p.id}>{p.displayName}</option>
                      ))}
                    </optgroup>
                  </select>
                </label>

                <label className="field">
                  <span>已配置服务</span>
                  <div className="inline-group">
                    <select
                      value={creatingProvider ? "__new__" : providerDraft?.id ?? ""}
                      onChange={(event) => selectProvider(event.target.value)}
                      disabled={providerBusy}
                    >
                      {creatingProvider && <option value="__new__">新模型服务</option>}
                      {profiles.map((p) => (
                        <option key={p.id} value={p.id}>{p.displayName}</option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className="icon-button"
                      title="新建服务"
                      onClick={() => {
                        setProviderDraft(newProviderDraft());
                        setCreatingProvider(true);
                        setSecret("");
                        setSecretExists(false);
                      }}
                    >
                      <Plus size={15} />
                    </button>
                  </div>
                </label>
              </div>

              {presetNote && <p className="field-hint">{presetNote}</p>}

              {providerDraft && (
                <>
                  <div className="form-grid-2">
                    <label className="field">
                      <span>显示名称</span>
                      <input
                        value={providerDraft.displayName}
                        onChange={(e) => setProviderDraft({ ...providerDraft, displayName: e.target.value })}
                        placeholder="如 DeepSeek"
                        required
                      />
                    </label>
                    <label className="field">
                      <span>服务 ID</span>
                      <input
                        value={providerDraft.id}
                        onChange={(e) => setProviderDraft({ ...providerDraft, id: e.target.value })}
                        disabled={!creatingProvider}
                        placeholder="deepseek"
                        required
                      />
                    </label>
                  </div>

                  <div className="field">
                    <span>协议类型</span>
                    <div className="segmented-control">
                      {PROVIDER_KIND_OPTIONS.map((opt) => (
                        <button
                          key={opt.value}
                          type="button"
                          className={providerDraft.kind === opt.value ? "is-active" : ""}
                          onClick={() => setProviderDraft({ ...providerDraft, kind: opt.value })}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <label className="field">
                    <span>API 根地址</span>
                    <input
                      type="url"
                      value={providerDraft.baseUrl}
                      onChange={(e) => setProviderDraft({ ...providerDraft, baseUrl: e.target.value })}
                      required
                    />
                  </label>

                  <label className="field">
                    <span>模型名称</span>
                    <div className="inline-group">
                      <input
                        value={providerDraft.model}
                        onChange={(e) => setProviderDraft({ ...providerDraft, model: e.target.value })}
                        list="provider-models-datalist"
                        required
                      />
                      <button
                        type="button"
                        className="icon-button"
                        onClick={() => void handleSniffModels()}
                        disabled={!desktop || sniffing}
                        title="拉取上游可用模型"
                      >
                        {sniffing ? <LoaderCircle size={15} className="is-spinning" /> : <RefreshCw size={15} />}
                      </button>
                    </div>
                    <datalist id="provider-models-datalist">
                      {models.map((m) => <option key={m} value={m} />)}
                    </datalist>
                  </label>

                  {providerDraft.kind !== "ollama" && (
                    <label className="field">
                      <span>
                        API Key {secretExists && <small className="tag-ok">（已安全保存在系统密钥链）</small>}
                      </span>
                      <div className="inline-group">
                        <input
                          type={showSecret ? "text" : "password"}
                          value={secret}
                          onChange={(e) => setSecret(e.target.value)}
                          placeholder={secretExists ? "留空保持不变，输入新 Key 可覆盖" : "粘贴 API Key"}
                          disabled={!desktop}
                        />
                        <button type="button" className="icon-button" onClick={() => setShowSecret(!showSecret)}>
                          {showSecret ? <EyeOff size={15} /> : <Eye size={15} />}
                        </button>
                        {secretExists && selectedProfile && (
                          <button
                            type="button"
                            className="icon-button danger-action"
                            title="清除已存 Key"
                            onClick={async () => {
                              await deleteProviderSecret(selectedProfile.id);
                              setSecretExists(false);
                              setProviderMsg("凭据已清除");
                            }}
                          >
                            <Trash2 size={15} />
                          </button>
                        )}
                      </div>
                    </label>
                  )}

                  <label className="toggle-row">
                    <span>启用此模型服务</span>
                    <input
                      type="checkbox"
                      checked={providerDraft.enabled}
                      onChange={(e) => setProviderDraft({ ...providerDraft, enabled: e.target.checked })}
                    />
                  </label>

                  {providerMsg && <div className="status-note">{providerMsg}</div>}

                  <footer className="modal-footer">
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void handleTestProvider()}
                      disabled={!desktop || providerBusy}
                    >
                      <ServerCog size={14} /> 测试连接
                    </button>
                    <button type="submit" className="btn primary" disabled={!desktop || providerBusy}>
                      {providerBusy ? <LoaderCircle size={14} className="is-spinning" /> : <KeyRound size={14} />}
                      保存服务
                    </button>
                  </footer>
                </>
              )}
            </form>
          )}

          {tab === "skills" && (
            <div className="settings-form">
              <div className="skill-import-box">
                <div className="skill-import-head">
                  <div>
                    <strong>导入本地 SKILL.md 目录</strong>
                    <span className="field-hint">原生兼容 lieflat-gongwen 及任意标准 SKILL.md 文件夹</span>
                  </div>
                  <button
                    type="button"
                    className="btn primary"
                    onClick={() => void handlePickAndImportSkill()}
                    disabled={!desktop || skillBusy}
                  >
                    <FolderInput size={14} /> 选择文件夹导入
                  </button>
                </div>
                <div className="inline-group">
                  <input
                    value={importPath}
                    onChange={(e) => setImportPath(e.target.value)}
                    placeholder="或直接粘贴本机目录路径，如 D:\skills\lieflat-gongwen"
                    disabled={!desktop || skillBusy}
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => void handleImportSkill()}
                    disabled={!desktop || skillBusy || !importPath.trim()}
                  >
                    路径导入
                  </button>
                </div>
                <div className="skill-folder-actions">
                  {skillRoot && <code className="path-code" title={skillRoot}>{skillRoot}</code>}
                  <div className="inline-group">
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void openSkillsFolder()}
                      disabled={!desktop}
                    >
                      <FolderOpen size={14} /> 打开技能目录
                    </button>
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void handleReloadSkills()}
                      disabled={!desktop || skillBusy}
                    >
                      <RefreshCw size={14} className={skillBusy ? "is-spinning" : undefined} /> 刷新
                    </button>
                  </div>
                </div>
              </div>

              {skillMsg && (
                <div className={skillMsg.error ? "inline-banner is-error" : "inline-banner"}>
                  {skillMsg.text}
                </div>
              )}

              {skillIssues.length > 0 && (
                <div className="inline-banner is-error">
                  部分目录未能加载：{skillIssues.join("；")}
                </div>
              )}

              <div className="skill-card-list">
                {skills.map((skill) => {
                  const enabled = isSkillEnabled(skill.id);
                  return (
                    <div className={enabled ? "skill-card is-enabled" : "skill-card"} key={skill.id}>
                      <label className="skill-card-head">
                        <input
                          type="checkbox"
                          checked={enabled}
                          onChange={() => toggleSkill(skill.id)}
                        />
                        <div className="skill-card-info">
                          <div className="skill-card-title">
                            <Sparkles size={13} />
                            <strong>{skill.name}</strong>
                            <span className="chip chip-neutral">
                              {skill.source === "builtin" ? "内置" : "用户导入"}
                            </span>
                            <small>{skill.fileCount} 个文件</small>
                            {skill.hasScripts && <span className="chip chip-ok">含自检脚本</span>}
                          </div>
                          <p>{skill.description}</p>
                        </div>
                      </label>
                      {skill.source === "user" && (
                        <button
                          type="button"
                          className="icon-button small danger-action"
                          title="移除此用户技能"
                          onClick={() => void handleRemoveSkill(skill.id)}
                        >
                          <Trash2 size={14} />
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>

              <label className="toggle-row">
                <span>
                  <b>允许 Agent 执行技能自带 Python 脚本</b>
                  <small>默认关闭；即使关闭，秉笔也已内置零依赖 Rust 版 lieflat-gongwen 体检引擎。</small>
                </span>
                <input
                  type="checkbox"
                  checked={draft.allowSkillScripts}
                  onChange={(e) => setDraft({ ...draft, allowSkillScripts: e.target.checked })}
                />
              </label>

              <div className="ref-folder-box">
                <div className="skill-import-head">
                  <div>
                    <strong>本机参考资料目录（按需检索）</strong>
                    <span className="field-hint">
                      挂载本单位材料/制度/台账目录后，AI 写稿时可按关键词只读检索（支持 md / txt / docx / pdf / ofd / xlsx / wps）。
                    </span>
                  </div>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => void handleAddReferenceFolder()}
                    disabled={!desktop || saving}
                  >
                    <Plus size={14} /> 添加参考目录
                  </button>
                </div>
                {draft.referenceFolders.length === 0 ? (
                  <p className="ref-folder-empty">尚未挂载本地参考目录；单次写稿仍可直接把文件拖入对话框。</p>
                ) : (
                  <ul className="ref-folder-list">
                    {draft.referenceFolders.map((folder, index) => (
                      <li key={folder} className="ref-folder-item">
                        <FolderOpen size={13} />
                        <code className="path-code" title={folder}>{folder}</code>
                        <button
                          type="button"
                          className="icon-button small"
                          title="在文件管理器中打开"
                          onClick={() => void openReferenceFolder(index).catch((err) => setSkillMsg({ text: ipcErrorMessage(err), error: true }))}
                          disabled={!desktop}
                        >
                          <FolderOpen size={13} />
                        </button>
                        <button
                          type="button"
                          className="icon-button small danger-action"
                          title="移除该参考目录"
                          onClick={() => void handleRemoveReferenceFolder(index)}
                        >
                          <Trash2 size={13} />
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>

              <footer className="modal-footer">
                <button type="button" className="btn primary" onClick={() => void handleSaveSettings()} disabled={saving}>
                  <Check size={14} /> 保存技能设置
                </button>
              </footer>
            </div>
          )}

          {tab === "general" && (
            <form className="settings-form" onSubmit={handleSaveSettings}>
              <div className="field">
                <span>默认写作节奏</span>
                <div className="segmented-control">
                  {MODE_OPTIONS.map((opt) => (
                    <button
                      key={opt.value}
                      type="button"
                      className={draft.writingMode === opt.value ? "is-active" : ""}
                      onClick={() => setDraft({ ...draft, writingMode: opt.value })}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="field">
                <span>界面主题</span>
                <div className="segmented-control">
                  {THEME_OPTIONS.map((opt) => (
                    <button
                      key={opt.value}
                      type="button"
                      className={draft.theme === opt.value ? "is-active" : ""}
                      onClick={() => setDraft({ ...draft, theme: opt.value })}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>

              <label className="toggle-row">
                <span>
                  <b>自动保存</b>
                  <small>停止编辑 1.2 秒后自动写入本地 SQLite 版本库</small>
                </span>
                <input
                  type="checkbox"
                  checked={draft.autosaveEnabled}
                  onChange={(e) => setDraft({ ...draft, autosaveEnabled: e.target.checked })}
                />
              </label>

              <div className="field">
                <span>本单位机关红头 DOCX 模板</span>
                <div className="inline-group">
                  <span className={templateConfigured ? "chip chip-ok" : "chip chip-neutral"}>
                    {templateConfigured ? "已配置机关模板" : "使用 GB/T 9704 默认生成"}
                  </span>
                  <label className="btn">
                    <FileUp size={14} /> 上传模板
                    <input
                      className="visually-hidden"
                      type="file"
                      accept=".docx"
                      disabled={!desktop}
                      onChange={(e) => {
                        void handleUploadTemplate(e.target.files?.[0] ?? null);
                        e.target.value = "";
                      }}
                    />
                  </label>
                  {templateConfigured && (
                    <button
                      type="button"
                      className="icon-button danger-action"
                      title="恢复默认模板"
                      onClick={async () => {
                        await deleteDocxTemplate();
                        setTemplateConfigured(false);
                        setTemplateMsg("已恢复默认 GB/T 9704 导出");
                      }}
                    >
                      <Trash2 size={14} />
                    </button>
                  )}
                </div>
                {templateMsg && <span className="field-hint">{templateMsg}</span>}
              </div>

              <div className="field">
                <span>公文字体映射（可选）</span>
                {fontProbe?.supported && fontProbe.missing.length > 0 && (
                  <div className="inline-banner">
                    <ShieldAlert size={13} />
                    系统缺少：{fontProbe.missing.join("、")}，可在此指定替代字体。
                  </div>
                )}
                <div className="font-map-grid">
                  {FONT_FIELDS.map((font) => (
                    <label className="font-map-row" key={font}>
                      <span>{font}</span>
                      <input
                        value={draft.fontMappings[font] ?? ""}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            fontMappings: { ...draft.fontMappings, [font]: e.target.value },
                          })
                        }
                        placeholder="使用默认回退"
                      />
                    </label>
                  ))}
                </div>
              </div>

              <div className="field">
                <span>版本与更新</span>
                <div className="inline-group">
                  <span className="field-hint">秉笔 v2.0.0</span>
                  <button
                    type="button"
                    className="btn"
                    disabled={!desktop || updateBusy}
                    onClick={async () => {
                      setUpdateBusy(true);
                      setUpdateMsg(null);
                      try {
                        setUpdateResult(await checkForUpdate());
                      } catch (err) {
                        setUpdateMsg(ipcErrorMessage(err));
                      } finally {
                        setUpdateBusy(false);
                      }
                    }}
                  >
                    <RefreshCw size={13} className={updateBusy ? "is-spinning" : undefined} /> 检查更新
                  </button>
                  {updateResult?.available && (
                    <button type="button" className="btn primary" onClick={() => void onInstallUpdate()}>
                      <Download size={13} /> 安装 v{updateResult.version}
                    </button>
                  )}
                </div>
                {updateMsg && <span className="field-hint">{updateMsg}</span>}
              </div>

              <footer className="modal-footer">
                <button type="button" className="btn" onClick={onClose}>取消</button>
                <button type="submit" className="btn primary" disabled={saving}>
                  <Check size={14} /> 保存设置
                </button>
              </footer>
            </form>
          )}
        </div>
      </section>
    </div>
  );
}
