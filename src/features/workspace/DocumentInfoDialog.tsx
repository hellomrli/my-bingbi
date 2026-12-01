import { Info, X } from "lucide-react";
import { useModal } from "../../hooks/useModal";
import { DOCUMENT_TYPE_LABELS, SECURITY_LABELS, type DocumentType, type SecurityLevel } from "../../lib/types";
import { useStudioStore } from "../../store/studio";

interface DocumentInfoDialogProps {
  open: boolean;
  onClose: () => void;
}

/** Optional GB/T 9704 header/sign-off metadata, kept tucked away until needed. */
export function DocumentInfoDialog({ open, onClose }: DocumentInfoDialogProps) {
  const document = useStudioStore((state) => state.document);
  const updateDocumentType = useStudioStore((state) => state.updateDocumentType);
  const updateSecurityLevel = useStudioStore((state) => state.updateSecurityLevel);
  const updateHeader = useStudioStore((state) => state.updateHeader);
  const updateRecipient = useStudioStore((state) => state.updateRecipient);
  const updateSigner = useStudioStore((state) => state.updateSigner);
  const updateDate = useStudioStore((state) => state.updateDate);
  const sectionRef = useModal<HTMLElement>(open, onClose);

  if (!open) return null;

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <section ref={sectionRef} className="modal document-info" role="dialog" aria-modal="true" aria-labelledby="document-info-title" tabIndex={-1}>
        <header className="modal-header">
          <div>
            <span className="modal-eyebrow"><Info size={13} /> 红头与版记（可选）</span>
            <h2 id="document-info-title">公文版式信息</h2>
          </div>
          <button className="icon-button" type="button" onClick={onClose} aria-label="关闭公文版式信息">
            <X size={16} />
          </button>
        </header>

        <p className="modal-note">
          事务性材料（调研报告、讲话稿、经验材料等）通常无需填写红头与发文字号；法定公文需要正式红头、主送机关或落款时，在此补填即可同步到版式预览与 Word/PDF 导出。
        </p>

        <div className="form-grid-2">
          <label className="field">
            <span>公文类型</span>
            <select value={document.meta.docType} onChange={(event) => updateDocumentType(event.target.value as DocumentType)}>
              {Object.entries(DOCUMENT_TYPE_LABELS).map(([value, label]) => (
                <option key={value} value={value}>{label}</option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>密级</span>
            <select value={document.meta.securityLevel} onChange={(event) => updateSecurityLevel(event.target.value as SecurityLevel)}>
              {Object.entries(SECURITY_LABELS).map(([value, label]) => (
                <option key={value} value={value}>{label}</option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>发文机关标志（红头）</span>
            <input
              value={document.header?.issuingAuthorityMark ?? ""}
              onChange={(event) => updateHeader("issuingAuthorityMark", event.target.value)}
              placeholder="例如：××市人民政府文件"
            />
          </label>
          <label className="field">
            <span>发文字号</span>
            <input
              value={document.header?.documentNumber ?? ""}
              onChange={(event) => updateHeader("documentNumber", event.target.value)}
              placeholder="例如：×政发〔2026〕12号"
            />
          </label>
          <label className="field">
            <span>签发人（上行文可选）</span>
            <input
              value={document.header?.signer ?? ""}
              onChange={(event) => updateHeader("signer", event.target.value)}
              placeholder="姓名"
            />
          </label>
          <label className="field">
            <span>主送机关</span>
            <input
              value={document.body.mainRecipients.join("、")}
              onChange={(event) => updateRecipient(event.target.value)}
              placeholder="多个机关用顿号分隔，可留空"
            />
          </label>
          <label className="field">
            <span>发文机关署名</span>
            <input
              value={document.body.signer?.authority ?? ""}
              onChange={(event) => updateSigner(event.target.value)}
              placeholder="落款单位名称"
            />
          </label>
          <label className="field">
            <span>成文日期</span>
            <input
              value={document.body.date?.value ?? ""}
              onChange={(event) => updateDate(event.target.value)}
              placeholder="例如：2026年12月1日"
            />
          </label>
        </div>

        <footer className="modal-footer">
          <button className="btn primary" type="button" onClick={onClose}>完成</button>
        </footer>
      </section>
    </div>
  );
}
