import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Copy,
  FileText,
  Grid3X3,
  LayoutTemplate,
  PenLine,
} from "lucide-react";
import { useRef } from "react";
import { countVisibleChars } from "../../lib/markdown";
import { GENRE_OPTIONS, type CheckupReport, type PlaceholderItem } from "../../lib/types";
import { useStudioStore } from "../../store/studio";
import { DocumentPreview } from "../preview/DocumentPreview";

interface DocumentCanvasProps {
  checkup: CheckupReport | null;
  onGenreChange: (genre: string | null) => void;
  onOpenCheckup: () => void;
  onCopyPlainText: () => void;
}

export function DocumentCanvas({
  checkup,
  onGenreChange,
  onOpenCheckup,
  onCopyPlainText,
}: DocumentCanvasProps) {
  const document = useStudioStore((state) => state.document);
  const markdown = useStudioStore((state) => state.markdown);
  const declaredGenre = useStudioStore((state) => state.declaredGenre);
  const view = useStudioStore((state) => state.view);
  const showGrid = useStudioStore((state) => state.showGrid);
  const setTitle = useStudioStore((state) => state.setTitle);
  const setMarkdown = useStudioStore((state) => state.setMarkdown);
  const setView = useStudioStore((state) => state.setView);
  const toggleGrid = useStudioStore((state) => state.toggleGrid);

  const editorRef = useRef<HTMLTextAreaElement>(null);

  const charCount = checkup?.charCount ?? countVisibleChars(markdown);
  const placeholders = checkup?.placeholders ?? [];
  const hardCount = checkup?.hardConflictCount ?? 0;

  function locatePlaceholder(item: PlaceholderItem) {
    if (view !== "edit") {
      setView("edit");
    }
    requestAnimationFrame(() => {
      const textarea = editorRef.current;
      if (!textarea) return;
      const index = markdown.indexOf(item.raw);
      if (index < 0) {
        textarea.focus();
        return;
      }
      textarea.focus();
      textarea.setSelectionRange(index, index + item.raw.length);
      // Approximate scroll position so long drafts jump right into view.
      const before = markdown.slice(0, index);
      const lineNumber = before.split("\n").length;
      const totalLines = Math.max(1, markdown.split("\n").length);
      textarea.scrollTop = Math.max(0, (textarea.scrollHeight * (lineNumber - 3)) / totalLines);
    });
  }

  return (
    <section className="canvas-pane" aria-label="公文画布">
      <header className="canvas-bar">
        <div className="view-segmented" role="tablist" aria-label="视图切换">
          <button
            type="button"
            role="tab"
            aria-selected={view === "edit"}
            className={view === "edit" ? "is-active" : ""}
            onClick={() => setView("edit")}
          >
            <PenLine size={13} />
            连续编辑
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={view === "preview"}
            className={view === "preview" ? "is-active" : ""}
            onClick={() => setView("preview")}
          >
            <LayoutTemplate size={13} />
            红头版式
          </button>
        </div>

        <div className="canvas-bar-right">
          <select
            className="compact-select"
            aria-label="体检文体"
            title="选择目标文体以对照 lieflat-gongwen 语料参数"
            value={declaredGenre ?? ""}
            onChange={(event) => onGenreChange(event.target.value || null)}
          >
            <option value="">
              {checkup?.metrics ? `自动：${checkup.metrics.genre}` : "文体：自动匹配"}
            </option>
            {GENRE_OPTIONS.map((group) => (
              <optgroup key={group.group} label={group.group}>
                {group.items.map((item) => (
                  <option key={item} value={item}>{item}</option>
                ))}
              </optgroup>
            ))}
          </select>

          <span className="canvas-stat">{charCount.toLocaleString("zh-CN")} 字</span>

          <button
            type="button"
            className={
              hardCount > 0
                ? "checkup-pill is-danger"
                : placeholders.length > 0
                  ? "checkup-pill is-warn"
                  : "checkup-pill is-ok"
            }
            onClick={onOpenCheckup}
            title="打开公文参数体检与待补清单（不阻断导出）"
          >
            {hardCount > 0 ? (
              <AlertTriangle size={13} />
            ) : placeholders.length > 0 ? (
              <Activity size={13} />
            ) : (
              <CheckCircle2 size={13} />
            )}
            <span>
              {hardCount > 0
                ? `${hardCount} 项硬冲突`
                : checkup?.metrics
                  ? "无硬冲突"
                  : "体检"}
              {placeholders.length > 0 ? ` · ${placeholders.length} 处待补` : ""}
            </span>
          </button>

          {view === "preview" && (
            <button
              type="button"
              className={showGrid ? "icon-button is-active" : "icon-button"}
              onClick={toggleGrid}
              title={showGrid ? "隐藏 22×28 国标字格" : "显示 22×28 国标字格"}
              aria-label="切换字格"
            >
              <Grid3X3 size={15} />
            </button>
          )}

          <button
            type="button"
            className="icon-button"
            onClick={onCopyPlainText}
            disabled={!markdown.trim()}
            title="复制纯文本（标题 + 正文）"
            aria-label="复制纯文本"
          >
            <Copy size={15} />
          </button>
        </div>
      </header>

      {placeholders.length > 0 && view === "edit" && (
        <div className="placeholder-strip" aria-label="待补占位符快捷定位">
          <span className="placeholder-strip-label">待补项（点击跳转填空）：</span>
          <div className="placeholder-strip-items">
            {placeholders.slice(0, 12).map((item, idx) => (
              <button
                type="button"
                key={`${item.raw}-${idx}`}
                className="placeholder-chip"
                onClick={() => locatePlaceholder(item)}
                title={`第 ${item.line} 行：${item.raw}`}
              >
                {item.raw}
              </button>
            ))}
            {placeholders.length > 12 && (
              <button type="button" className="text-link" onClick={onOpenCheckup}>
                查看全部 {placeholders.length} 处 →
              </button>
            )}
          </div>
        </div>
      )}

      {view === "preview" ? (
        <div className="canvas-preview-wrap">
          <DocumentPreview />
        </div>
      ) : (
        <div className="canvas-editor-scroll">
          {!markdown.trim() && !document.body.title.text.trim() ? (
            <div className="canvas-empty-hint">
              <FileText size={28} />
              <strong>右侧文稿画布</strong>
              <p>
                确认骨架或发送需求后，AI 会直接把完整公文写入这里。你也可以随时直接开始打字，或切换到「红头版式」查看 GB/T 9704 效果。
              </p>
            </div>
          ) : null}
          <div className="continuous-paper">
            <input
              className="continuous-title-input"
              aria-label="公文标题"
              value={document.body.title.text}
              onChange={(event) => setTitle(event.target.value)}
              placeholder="在此输入或由 AI 生成公文标题"
            />
            <textarea
              ref={editorRef}
              className="continuous-body-textarea"
              aria-label="公文正文"
              value={markdown}
              onChange={(event) => setMarkdown(event.target.value)}
              placeholder="正文将在此连续呈现，支持直接编辑；一级标题用“一、”，二级用“（一）”，三级用“1.”，段间空一行即可自动套用 GB/T 9704 排版。"
            />
          </div>
        </div>
      )}
    </section>
  );
}
