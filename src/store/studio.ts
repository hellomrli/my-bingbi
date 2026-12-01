import { create } from "zustand";
import { createId } from "../lib/id";
import { applyMarkdownLocally, createLocalEmptyDocument, odocToMarkdownLocally } from "../lib/markdown";
import type {
  AppTheme,
  CheckupReport,
  ConversationMessage,
  DocumentType,
  ODoc,
  ReferenceAttachment,
  SecurityLevel,
} from "../lib/types";

export type CanvasView = "edit" | "preview";

interface StudioState {
  document: ODoc;
  markdown: string;
  declaredGenre: string | null;
  messages: ConversationMessage[];
  references: ReferenceAttachment[];
  checkup: CheckupReport | null;
  view: CanvasView;
  showGrid: boolean;
  theme: AppTheme;
  dirty: boolean;
  savedAt: number | null;

  loadDocumentState: (doc: ODoc, markdown: string, messages: ConversationMessage[], declaredGenre: string | null, savedAt: number | null) => void;
  setMarkdown: (markdown: string) => void;
  setTitle: (title: string) => void;
  setDeclaredGenre: (genre: string | null) => void;
  applyAgentDraft: (doc: ODoc, markdown: string, genre: string | null) => void;
  setMessages: (messages: ConversationMessage[]) => void;
  appendMessage: (message: ConversationMessage) => void;
  addReferences: (items: ReferenceAttachment[]) => void;
  removeReference: (id: string) => void;
  clearReferences: () => void;
  setCheckup: (report: CheckupReport | null) => void;
  setView: (view: CanvasView) => void;
  toggleGrid: () => void;
  setTheme: (theme: AppTheme) => void;
  markSaved: (savedAt: number) => void;

  // Optional document metadata (for statutory documents)
  updateDocumentType: (docType: DocumentType) => void;
  updateSecurityLevel: (level: SecurityLevel) => void;
  updateHeader: (field: "issuingAuthorityMark" | "documentNumber" | "signer", value: string) => void;
  updateRecipient: (value: string) => void;
  updateSigner: (authority: string) => void;
  updateDate: (value: string) => void;
}

const initialDoc = createLocalEmptyDocument();

export const useStudioStore = create<StudioState>((set) => ({
  document: initialDoc,
  markdown: "",
  declaredGenre: null,
  messages: [],
  references: [],
  checkup: null,
  view: "edit",
  showGrid: false,
  theme: "system",
  dirty: false,
  savedAt: null,

  loadDocumentState: (document, markdown, messages, declaredGenre, savedAt) =>
    set({
      document,
      markdown: markdown || odocToMarkdownLocally(document),
      messages,
      declaredGenre,
      references: [],
      checkup: null,
      dirty: false,
      savedAt,
    }),

  setMarkdown: (markdown) =>
    set((state) => ({
      markdown,
      document: applyMarkdownLocally(state.document, markdown, state.document.body.title.text),
      dirty: true,
    })),

  setTitle: (title) =>
    set((state) => ({
      document: {
        ...state.document,
        revision: state.document.revision + 1,
        body: {
          ...state.document.body,
          title: { ...state.document.body.title, text: title },
        },
      },
      dirty: true,
    })),

  setDeclaredGenre: (declaredGenre) => set({ declaredGenre }),

  applyAgentDraft: (document, markdown, genre) =>
    set((state) => ({
      document,
      markdown,
      declaredGenre: genre ?? state.declaredGenre,
      dirty: false,
      savedAt: Date.now(),
    })),

  setMessages: (messages) => set({ messages }),

  appendMessage: (message) =>
    set((state) => ({ messages: [...state.messages, message] })),

  addReferences: (items) =>
    set((state) => {
      const existingLabels = new Set(state.references.map((item) => item.label));
      const merged = [...state.references];
      for (const item of items) {
        if (!existingLabels.has(item.label)) {
          merged.push(item);
          existingLabels.add(item.label);
        }
      }
      return { references: merged };
    }),

  removeReference: (id) =>
    set((state) => ({ references: state.references.filter((item) => item.id !== id) })),

  clearReferences: () => set({ references: [] }),

  setCheckup: (checkup) => set({ checkup }),
  setView: (view) => set({ view }),
  toggleGrid: () => set((state) => ({ showGrid: !state.showGrid })),
  setTheme: (theme) => set({ theme }),
  markSaved: (savedAt) => set({ dirty: false, savedAt }),

  updateDocumentType: (docType) =>
    set((state) => ({
      document: {
        ...state.document,
        revision: state.document.revision + 1,
        meta: { ...state.document.meta, docType },
      },
      dirty: true,
    })),

  updateSecurityLevel: (securityLevel) =>
    set((state) => ({
      document: {
        ...state.document,
        revision: state.document.revision + 1,
        meta: { ...state.document.meta, securityLevel },
      },
      dirty: true,
    })),

  updateHeader: (field, value) =>
    set((state) => {
      const header = state.document.header ?? {
        id: createId("header"),
        issuingAuthorityMark: "",
        documentNumber: null,
        signer: null,
      };
      const normalized = field === "issuingAuthorityMark" ? value : (value.trim() ? value : null);
      return {
        document: {
          ...state.document,
          revision: state.document.revision + 1,
          header: { ...header, [field]: normalized },
        },
        dirty: true,
      };
    }),

  updateRecipient: (value) =>
    set((state) => {
      const recipients = value
        .split(/[、，,;\n]/)
        .map((item) => item.trim())
        .filter(Boolean);
      return {
        document: {
          ...state.document,
          revision: state.document.revision + 1,
          body: { ...state.document.body, mainRecipients: recipients },
        },
        dirty: true,
      };
    }),

  updateSigner: (authority) =>
    set((state) => ({
      document: {
        ...state.document,
        revision: state.document.revision + 1,
        body: {
          ...state.document.body,
          signer: authority.trim()
            ? { id: state.document.body.signer?.id ?? createId("signer"), authority, representative: null }
            : null,
        },
      },
      dirty: true,
    })),

  updateDate: (value) =>
    set((state) => ({
      document: {
        ...state.document,
        revision: state.document.revision + 1,
        body: {
          ...state.document.body,
          date: value.trim()
            ? { id: state.document.body.date?.id ?? createId("date"), value }
            : null,
        },
      },
      dirty: true,
    })),
}));
