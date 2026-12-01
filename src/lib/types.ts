// Shared TypeScript contracts matching the Rust kernel (odoc-model, odoc-llm, odoc-skill, odoc-lint, odoc-engine, odoc-store).

export type DocumentType =
  | "request"
  | "notice"
  | "report"
  | "letter"
  | "minutes"
  | "summary"
  | "decision"
  | "announcement"
  | "regulation"
  | "proclamation"
  | "reply"
  | "instruction"
  | "proposal"
  | "work_plan"
  | "work_report"
  | "briefing"
  | "speech"
  | "presentation"
  | "memo"
  | "invitation"
  | "certificate"
  | "other";

export type SecurityLevel = "public" | "internal" | "secret" | "confidential";
export type Urgency = "normal" | "urgent" | "extra_urgent";
export type DocumentStatus = "draft" | "review" | "final";
export type HeadingLevel = "l1" | "l2" | "l3" | "l4";
export type ListStyle = "ordered" | "unordered";

export interface DocMeta {
  docType: DocumentType;
  customDocType: string | null;
  securityLevel: SecurityLevel;
  urgency: Urgency;
  copyNumber: string | null;
  status: DocumentStatus;
}

export interface Header {
  id: string;
  issuingAuthorityMark: string;
  documentNumber: string | null;
  signer: string | null;
}

export interface Title {
  id: string;
  text: string;
}

export interface ListItem {
  id: string;
  content: string;
}

export interface TableCell {
  id: string;
  content: string;
}

export interface TableRow {
  id: string;
  cells: TableCell[];
}

export type Block =
  | { type: "heading"; id: string; level: HeadingLevel; content: string }
  | { type: "paragraph"; id: string; content: string }
  | { type: "list"; id: string; style: ListStyle; items: ListItem[] }
  | { type: "table"; id: string; rows: TableRow[] }
  | { type: "quote"; id: string; content: string };

export interface Attachment {
  id: string;
  order: number;
  title: string;
  note: string | null;
}

export interface Signer {
  id: string;
  authority: string;
  representative: string | null;
}

export interface OfficialDate {
  id: string;
  value: string;
}

export interface Body {
  id: string;
  title: Title;
  mainRecipients: string[];
  blocks: Block[];
  attachments: Attachment[];
  signer: Signer | null;
  date: OfficialDate | null;
  note: string | null;
}

export interface Footer {
  id: string;
  copyRecipients: string[];
  printingAuthority: string | null;
  printingDate: string | null;
}

export interface FactLedger {
  facts: Array<Record<string, unknown>>;
}

export interface ODoc {
  schemaVersion: string;
  id: string;
  revision: number;
  meta: DocMeta;
  header: Header | null;
  body: Body;
  footer: Footer | null;
  facts: FactLedger;
  provenance: Array<Record<string, unknown>>;
}

// ── Providers & Config ──

export type ProviderKind = "openai_compatible" | "anthropic" | "ollama";

export interface ProviderProfileInput {
  id: string;
  kind: ProviderKind;
  displayName: string;
  baseUrl: string;
  model: string;
  enabled: boolean;
}

export interface ProviderProfile extends ProviderProfileInput {
  isLocal: boolean;
}

export interface Capabilities {
  streaming: boolean;
  jsonMode: boolean;
  toolCalling: boolean;
  embeddings: boolean;
  contextWindow: number | null;
  isLocal: boolean;
}

export interface ConnectionTestResult {
  providerId: string;
  model: string;
  latencyMs: number;
  capabilities: Capabilities;
}

export interface TokenUsage {
  promptTokens: number;
  completionTokens: number;
  totalTokens: number;
}

export type AppTheme = "system" | "light" | "dark";
export type WritingMode = "outline_first" | "direct";

export interface AppConfig {
  schemaVersion: number;
  theme: AppTheme;
  autosaveEnabled: boolean;
  writingMode: WritingMode;
  fontMappings: Record<string, string>;
  activeSkillIds: string[];
  referenceFolders: string[];
  allowSkillScripts: boolean;
  autoUpdateEnabled: boolean;
  crashReportingEnabled: boolean;
}

// ── Skills ──

export type SkillSource = "builtin" | "user";

export interface SkillSummary {
  id: string;
  name: string;
  description: string;
  source: SkillSource;
  hasScripts: boolean;
  fileCount: number;
  rootPath: string;
}

// ── Checkup & lieflat-gongwen Metrics ──

export type Severity = "error" | "warn" | "info";
export type PlaceholderKind = "missing_fact" | "illustrative" | "verify_quote";

export interface PlaceholderItem {
  kind: PlaceholderKind;
  raw: string;
  label: string;
  line: number;
  startChar: number;
  endChar: number;
}

export interface Finding {
  id: string;
  severity: Severity;
  message: string;
  suggestion: string | null;
  token?: string;
}

export interface ConflictItem {
  key: string;
  actual: string;
  message: string;
  basis: string;
}

export interface MetricRow {
  key: string;
  label: string;
  actual: number;
  median: number;
  low: number;
  high: number;
  inRange: boolean;
}

export interface SectionWeight {
  name: string;
  chars: number;
  percent: number;
  isHeaviest: boolean;
}

export interface GenreMatch {
  genre: string;
  family: string;
  distance: number;
}

export interface BadWordHit {
  word: string;
  reason: string;
}

export interface GongwenMetricsReport {
  genre: string;
  family: string;
  isStatutory: boolean;
  statutoryNote: string | null;
  sampleN: number;
  idParam: string;
  charCount: number;
  avgSentenceLen: number;
  hardConflicts: ConflictItem[];
  softHints: ConflictItem[];
  metrics: MetricRow[];
  h1Titles: string[];
  h1AvgLen: number;
  h1Target: string | null;
  sectionWeights: SectionWeight[];
  focusSummary: string | null;
  punctuationNotes: string[];
  badWords: BadWordHit[];
  familyMismatchWarning: string | null;
  genreMatches: GenreMatch[];
}

export interface CheckupReport {
  charCount: number;
  placeholders: PlaceholderItem[];
  findings: Finding[];
  metrics: GongwenMetricsReport | null;
  hardConflictCount: number;
}

// ── Conversational Agent ──

export interface ReferenceAttachment {
  id: string;
  label: string;
  content: string;
  securityLevel?: SecurityLevel | null;
}

export interface ToolTrace {
  toolName: string;
  summary: string;
  ok: boolean;
}

export interface ConversationMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  toolTraces: ToolTrace[];
  createdAt: number;
}

export interface AgentTurnOutcome {
  assistantMessage: string;
  toolTraces: ToolTrace[];
  draftUpdated: boolean;
  title: string;
  markdown: string;
  document: ODoc;
  genre: string | null;
  checkup: CheckupReport | null;
  usage: TokenUsage;
}

export type AgentEvent =
  | { type: "thinking"; message: string }
  | { type: "tool_started"; tool_name: string; summary: string }
  | { type: "tool_finished"; tool_name: string; summary: string; ok: boolean }
  | { type: "text_delta"; content: string }
  | { type: "draft_updated"; title: string; markdown: string; document: ODoc; genre: string | null }
  | { type: "checkup_updated"; report: CheckupReport }
  | { type: "completed"; outcome: AgentTurnOutcome };

// ── Storage & Export DTOs ──

export interface SaveDocumentResult {
  documentId: string;
  revision: number;
  versionSeq: number;
  versionCreated: boolean;
  savedAt: number;
}

export interface DocumentSummary {
  id: string;
  title: string;
  docType: DocumentType;
  revision: number;
  status: DocumentStatus;
  versionCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface DocumentVersionSummary {
  seq: number;
  odocRevision: number;
  stage: string | null;
  createdAt: number;
}

export interface VersionDiff {
  documentId: string;
  leftSeq: number;
  rightSeq: number;
  leftText: string;
  rightText: string;
  addedLines: number;
  removedLines: number;
}

export interface RestoreVersionResult {
  document: ODoc;
  saved: SaveDocumentResult;
}

export interface LoadedConversationPayload {
  documentId: string;
  declaredGenre: string | null;
  messages: ConversationMessage[];
}

export interface DocxExportResult {
  bytes: number[];
  usedTemplate: boolean;
  fallbackReason: string | null;
}

export type PdfExportResult =
  | { kind: "pdf"; bytes: number[] }
  | { kind: "print_preview"; html: string };

export interface ExportCapabilities {
  customTemplateConfigured: boolean;
}

export interface UpdateCheckResult {
  available: boolean;
  version: string | null;
  currentVersion: string;
  installed: boolean;
}

export interface DroppedReference {
  fileName: string;
  text: string;
}

export const DOCUMENT_TYPE_LABELS: Record<DocumentType, string> = {
  request: "请示",
  notice: "通知",
  report: "报告",
  letter: "函",
  minutes: "纪要",
  summary: "总结",
  decision: "决定",
  announcement: "公告",
  regulation: "公报",
  proclamation: "通告",
  reply: "批复",
  instruction: "命令",
  proposal: "议案",
  work_plan: "工作方案",
  work_report: "工作意见",
  briefing: "简报",
  speech: "讲话稿",
  presentation: "经验材料",
  memo: "备忘录",
  invitation: "邀请函",
  certificate: "证明",
  other: "其他",
};

export const SECURITY_LABELS: Record<SecurityLevel, string> = {
  public: "公开",
  internal: "内部",
  secret: "秘密（仅本地）",
  confidential: "机密（仅本地）",
};

export const GENRE_OPTIONS: readonly { group: string; items: readonly string[] }[] = [
  {
    group: "事务材料（公文族 · lieflat-gongwen）",
    items: ["调研报告", "领导讲话", "工作意见", "经验材料", "工作方案", "经验总结"],
  },
  {
    group: "千字基层/党建（党建族 · lieflat-gongwen）",
    items: ["短经验材料"],
  },
  {
    group: "法定公文（GB/T 9704）",
    items: ["通知", "请示", "报告", "批复", "函", "纪要", "决定"],
  },
];
