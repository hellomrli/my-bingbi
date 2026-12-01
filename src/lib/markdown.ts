import { createId } from "./id";
import type { Block, HeadingLevel, ODoc } from "./types";

const CN_NUM = "[一二三四五六七八九十百]+";
const L1_RE = new RegExp(`^(${CN_NUM})、(.*)$`);
const L2_RE = new RegExp(`^[（(](${CN_NUM})[）)](.*)$`);
const L3_RE = /^(\d{1,3})[.．]\s*(\D.*)$/;
const L4_RE = /^[（(](\d{1,3})[）)](.*)$/;

function stripInline(text: string): string {
  return text.replace(/\*\*/g, "").replace(/__/g, "").replace(/`/g, "").trim();
}

function isStandaloneHeadingBody(body: string, maxChars: number): boolean {
  if (body.length > maxChars) return false;
  const periodIdx = body.indexOf("。");
  if (periodIdx >= 0 && body.slice(periodIdx + 1).trim().length > 0) return false;
  return true;
}

function detectHeading(line: string): { level: HeadingLevel; content: string } | null {
  const mdMatch = /^(#{2,5})\s+(.*)$/.exec(line);
  if (mdMatch) {
    const clean = stripInline(mdMatch[2]);
    const cn = detectCnHeading(clean);
    if (cn) return cn;
    const map: Record<number, HeadingLevel> = { 2: "l1", 3: "l2", 4: "l3", 5: "l4" };
    return { level: map[mdMatch[1].length] ?? "l1", content: clean };
  }
  return detectCnHeading(stripInline(line));
}

function detectCnHeading(clean: string): { level: HeadingLevel; content: string } | null {
  const m1 = L1_RE.exec(clean);
  if (m1 && m1[2].trim() && isStandaloneHeadingBody(m1[2].trim(), 60)) {
    return { level: "l1", content: m1[2].trim() };
  }
  const m2 = L2_RE.exec(clean);
  if (m2 && m2[2].trim() && isStandaloneHeadingBody(m2[2].trim(), 45)) {
    return { level: "l2", content: m2[2].trim() };
  }
  const m3 = L3_RE.exec(clean);
  if (m3 && m3[2].trim() && isStandaloneHeadingBody(m3[2].trim(), 45)) {
    return { level: "l3", content: m3[2].trim() };
  }
  const m4 = L4_RE.exec(clean);
  if (m4 && m4[2].trim() && isStandaloneHeadingBody(m4[2].trim(), 40)) {
    return { level: "l4", content: m4[2].trim() };
  }
  return null;
}

export function createLocalEmptyDocument(): ODoc {
  return {
    schemaVersion: "0.1.0",
    id: createId("doc"),
    revision: 0,
    meta: {
      docType: "report",
      customDocType: null,
      securityLevel: "internal",
      urgency: "normal",
      copyNumber: null,
      status: "draft",
    },
    header: {
      id: createId("header"),
      issuingAuthorityMark: "",
      documentNumber: null,
      signer: null,
    },
    body: {
      id: createId("body"),
      title: { id: createId("title"), text: "" },
      mainRecipients: [],
      blocks: [{ type: "paragraph", id: createId("p"), content: "" }],
      attachments: [],
      signer: null,
      date: null,
      note: null,
    },
    footer: null,
    facts: { facts: [] },
    provenance: [],
  };
}

/** Fast client-side Markdown -> ODoc sync so GB/T 9704 preview stays instant while typing. */
export function applyMarkdownLocally(document: ODoc, markdown: string, title?: string): ODoc {
  const blocks: Block[] = [];
  let buffer: string[] = [];
  let extractedTitle: string | null = null;

  const flush = () => {
    if (buffer.length === 0) return;
    const joined = stripInline(buffer.join(""));
    buffer = [];
    if (joined) blocks.push({ type: "paragraph", id: createId("p"), content: joined });
  };

  for (const raw of markdown.split(/\r?\n/)) {
    const trimmed = raw.trim();
    if (!trimmed || /^[-*_]{3,}$/.test(trimmed)) {
      flush();
      continue;
    }
    if (blocks.length === 0 && buffer.length === 0 && extractedTitle === null && trimmed.startsWith("# ")) {
      const candidate = stripInline(trimmed.slice(2));
      if (candidate && !detectCnHeading(candidate)) {
        extractedTitle = candidate;
        continue;
      }
    }
    if (trimmed.startsWith(">")) {
      flush();
      const q = stripInline(trimmed.slice(1));
      if (q) blocks.push({ type: "quote", id: createId("q"), content: q });
      continue;
    }
    const heading = detectHeading(trimmed);
    if (heading && heading.content) {
      flush();
      blocks.push({ type: "heading", id: createId("h"), level: heading.level, content: heading.content });
      continue;
    }
    buffer.push(trimmed);
  }
  flush();

  if (blocks.length === 0) {
    blocks.push({ type: "paragraph", id: createId("p"), content: "" });
  }

  return {
    ...document,
    revision: document.revision + 1,
    body: {
      ...document.body,
      title: {
        ...document.body.title,
        text: title !== undefined ? title : (extractedTitle ?? document.body.title.text),
      },
      blocks,
    },
  };
}

const CN_DIGITS = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
function cnNumeral(n: number): string {
  if (n <= 9) return CN_DIGITS[n] ?? String(n);
  if (n === 10) return "十";
  if (n < 20) return `十${CN_DIGITS[n - 10]}`;
  if (n < 100) return `${CN_DIGITS[Math.floor(n / 10)]}十${CN_DIGITS[n % 10]}`;
  return String(n);
}

export function odocToMarkdownLocally(document: ODoc): string {
  let l1 = 0;
  let l2 = 0;
  let l3 = 0;
  let l4 = 0;
  const parts: string[] = [];

  for (const block of document.body.blocks) {
    if (block.type === "heading") {
      const text = block.content.trim();
      if (!text) continue;
      if (block.level === "l1") {
        l1 += 1;
        l2 = 0;
        l3 = 0;
        l4 = 0;
        parts.push(L1_RE.test(text) ? text : `${cnNumeral(l1)}、${text}`);
      } else if (block.level === "l2") {
        l2 += 1;
        l3 = 0;
        l4 = 0;
        parts.push(L2_RE.test(text) ? text : `（${cnNumeral(l2)}）${text}`);
      } else if (block.level === "l3") {
        l3 += 1;
        l4 = 0;
        parts.push(L3_RE.test(text) ? text : `${l3}.${text}`);
      } else {
        l4 += 1;
        parts.push(L4_RE.test(text) ? text : `（${l4}）${text}`);
      }
    } else if (block.type === "paragraph") {
      if (block.content.trim()) parts.push(block.content.trim());
    } else if (block.type === "quote") {
      if (block.content.trim()) parts.push(`> ${block.content.trim()}`);
    } else if (block.type === "list") {
      const lines = block.items
        .map((item, idx) => `${idx + 1}. ${item.content.trim()}`)
        .filter((line) => line.length > 3);
      if (lines.length) parts.push(lines.join("\n"));
    } else if (block.type === "table") {
      const lines: string[] = [];
      block.rows.forEach((row, idx) => {
        const cells = row.cells.map((c) => c.content.trim());
        lines.push(`| ${cells.join(" | ")} |`);
        if (idx === 0) lines.push(`| ${cells.map(() => "---").join(" | ")} |`);
      });
      if (lines.length) parts.push(lines.join("\n"));
    }
  }
  return parts.join("\n\n");
}

export function countVisibleChars(text: string): number {
  return text.replace(/\s+/g, "").length;
}
