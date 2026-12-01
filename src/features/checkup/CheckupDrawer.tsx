import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Info,
  Sparkles,
  X,
} from "lucide-react";
import { useModal } from "../../hooks/useModal";
import type { CheckupReport, MetricRow } from "../../lib/types";

interface CheckupDrawerProps {
  open: boolean;
  report: CheckupReport | null;
  busy: boolean;
  onClose: () => void;
  onAskAiOptimize: (instruction: string) => void;
}

function formatNum(value: number): string {
  return Math.abs(value - Math.round(value)) < 1e-6 ? String(Math.round(value)) : value.toFixed(1);
}

function metricPositionPercent(row: MetricRow): number {
  if (row.high <= row.low) {
    return row.actual === row.low ? 50 : row.actual < row.low ? 8 : 92;
  }
  const ratio = (row.actual - row.low) / (row.high - row.low);
  // Map p25..p75 to 20%..80% of the visual track so out-of-range markers clearly sit on either side.
  return Math.max(4, Math.min(96, 20 + ratio * 60));
}

export function CheckupDrawer({
  open,
  report,
  busy,
  onClose,
  onAskAiOptimize,
}: CheckupDrawerProps) {
  const ref = useModal<HTMLElement>(open, onClose);
  if (!open) return null;

  const metrics = report?.metrics ?? null;
  const placeholders = report?.placeholders ?? [];
  const findings = report?.findings ?? [];

  function triggerOptimize() {
    const parts: string[] = ["请根据刚才的参数体检结果对右侧文稿做一次针对性精修："];
    if (metrics && metrics.hardConflicts.length > 0) {
      parts.push(`1. 必须修正以下硬冲突：${metrics.hardConflicts.map((c) => c.message).join("；")}。`);
    }
    if (metrics && metrics.punctuationNotes.length > 0) {
      parts.push(`2. 修正标点修辞问题：${metrics.punctuationNotes.join("；")}。`);
    }
    if (metrics && metrics.badWords.length > 0) {
      parts.push(`3. 替换避坑词：${metrics.badWords.map((b) => b.word).join("、")}。`);
    }
    if (findings.length > 0) {
      parts.push(`4. 修正错别字与格式提示：${findings.map((f) => f.message).join("；")}。`);
    }
    parts.push("注意：保留原有具体场面与真实细节，不要把文章洗平，保留所有【待补】占位符，修改完后用 update_draft 更新文稿。");
    onClose();
    onAskAiOptimize(parts.join("\n"));
  }

  return (
    <div className="drawer-backdrop" role="presentation" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <aside ref={ref} tabIndex={-1} className="checkup-drawer" role="dialog" aria-modal="true" aria-labelledby="checkup-title">
        <header className="drawer-header">
          <div>
            <span className="modal-eyebrow"><Activity size={13} /> 客观体检 · 永不阻断导出</span>
            <h2 id="checkup-title">公文参数体检</h2>
          </div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="关闭体检面板">
            <X size={16} />
          </button>
        </header>

        <div className="drawer-body">
          {!report ? (
            <div className="drawer-empty">还没有正文，生成或输入内容后自动体检。</div>
          ) : (
            <>
              {metrics && (
                <section className="checkup-card">
                  <div className="checkup-genre-head">
                    <strong>{metrics.genre}</strong>
                    <span className="chip chip-neutral">{metrics.family}</span>
                    {metrics.sampleN > 0 && <small>语料 n={metrics.sampleN}</small>}
                  </div>
                  <p className="checkup-id-param">{metrics.idParam}</p>
                  {metrics.statutoryNote && <p className="checkup-note">{metrics.statutoryNote}</p>}
                  {metrics.familyMismatchWarning && (
                    <div className="checkup-alert is-warn">
                      <AlertTriangle size={14} />
                      <span>{metrics.familyMismatchWarning}</span>
                    </div>
                  )}
                </section>
              )}

              {/* Hard conflicts */}
              {metrics && !metrics.isStatutory && (
                <section className="checkup-section">
                  <h3>硬冲突检查（文体错位才报错）</h3>
                  {metrics.hardConflicts.length === 0 ? (
                    <div className="checkup-alert is-ok">
                      <CheckCircle2 size={14} />
                      <span>无硬冲突，文体族与层级结构匹配。</span>
                    </div>
                  ) : (
                    metrics.hardConflicts.map((item) => (
                      <div className="checkup-alert is-danger" key={`${item.key}-${item.message}`}>
                        <AlertTriangle size={14} />
                        <div>
                          <strong>{item.message}</strong>
                          <small>实测 {item.key}={item.actual} · {item.basis}</small>
                        </div>
                      </div>
                    ))
                  )}
                  {metrics.softHints.map((hint) => (
                    <div className="checkup-alert is-warn" key={`${hint.key}-${hint.message}`}>
                      <Info size={14} />
                      <div>
                        <strong>{hint.message}</strong>
                        <small>实测 {hint.key}={hint.actual} · {hint.basis}</small>
                      </div>
                    </div>
                  ))}
                </section>
              )}

              {/* Placeholders */}
              <section className="checkup-section">
                <h3>待补占位符（{placeholders.length} 处）</h3>
                {placeholders.length === 0 ? (
                  <p className="checkup-muted">正文暂无未填的【待补】占位符。</p>
                ) : (
                  <ul className="checkup-list">
                    {placeholders.map((item, idx) => (
                      <li key={`${item.raw}-${idx}`}>
                        <span className="chip chip-warn">第 {item.line} 行</span>
                        <code>{item.raw}</code>
                      </li>
                    ))}
                  </ul>
                )}
              </section>

              {/* Quantitative parameter bars */}
              {metrics && metrics.metrics.length > 0 && (
                <section className="checkup-section">
                  <div className="section-title-row">
                    <h3>语料参数对照</h3>
                    <small>灰色带为常见区间 p25–p75，仅供参考</small>
                  </div>
                  <div className="metric-table">
                    {metrics.metrics.map((row) => (
                      <div className="metric-row" key={row.key}>
                        <span className="metric-label">{row.label}</span>
                        <span className={row.inRange ? "metric-val" : "metric-val is-out"}>
                          {formatNum(row.actual)}
                        </span>
                        <div className="metric-track" title={`中位 ${formatNum(row.median)}，常见 ${formatNum(row.low)}–${formatNum(row.high)}`}>
                          <span className="metric-band" />
                          <span
                            className={row.inRange ? "metric-dot is-in" : "metric-dot is-out"}
                            style={{ left: `${metricPositionPercent(row)}%` }}
                          />
                        </div>
                        <span className="metric-range">
                          {formatNum(row.low)}–{formatNum(row.high)}
                        </span>
                      </div>
                    ))}
                  </div>
                </section>
              )}

              {/* Section weights */}
              {metrics && metrics.sectionWeights.length > 1 && (
                <section className="checkup-section">
                  <h3>重心分布</h3>
                  {metrics.focusSummary && <p className="checkup-muted">{metrics.focusSummary}</p>}
                  <div className="weight-list">
                    {metrics.sectionWeights.map((sec, idx) => (
                      <div className="weight-row" key={`${sec.name}-${idx}`}>
                        <div className="weight-head">
                          <span>{sec.name}</span>
                          <small>{sec.chars} 字 · {sec.percent}%{sec.isHeaviest ? "（最重）" : ""}</small>
                        </div>
                        <div className="weight-bar">
                          <span
                            className={sec.isHeaviest ? "is-heaviest" : ""}
                            style={{ width: `${Math.min(100, sec.percent)}%` }}
                          />
                        </div>
                      </div>
                    ))}
                  </div>
                </section>
              )}

              {/* Punctuation, bad words & typos */}
              {((metrics?.punctuationNotes.length ?? 0) > 0 ||
                (metrics?.badWords.length ?? 0) > 0 ||
                findings.length > 0) && (
                <section className="checkup-section">
                  <h3>标点修辞、避坑词与错别字</h3>
                  <ul className="checkup-list">
                    {metrics?.punctuationNotes.map((note, idx) => (
                      <li key={`p-${idx}`}>{note}</li>
                    ))}
                    {metrics?.badWords.map((hit) => (
                      <li key={`bw-${hit.word}`}>
                        <strong>“{hit.word}”</strong> — {hit.reason}
                      </li>
                    ))}
                    {findings.map((finding) => (
                      <li key={finding.id}>{finding.message}</li>
                    ))}
                  </ul>
                </section>
              )}
            </>
          )}
        </div>

        <footer className="drawer-footer">
          <button
            type="button"
            className="btn primary"
            onClick={triggerOptimize}
            disabled={busy || !report}
          >
            <Sparkles size={14} />
            让 AI 按体检优化
          </button>
          <button type="button" className="btn" onClick={onClose}>
            关闭
          </button>
        </footer>
      </aside>
    </div>
  );
}
