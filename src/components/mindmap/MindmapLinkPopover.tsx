import { useTranslation } from "react-i18next";
import { Link2 } from "lucide-react";
import type { LinkDraft } from "./useMindmapRelationLinks";

/** 关系线标签编辑弹层（新建时输入说明文字，编辑时改文字或删除）。 */
export function MindmapLinkPopover({
  draft,
  fromName,
  toName,
  onChangeLabel,
  onSave,
  onCancel,
  onDelete,
}: {
  draft: LinkDraft;
  fromName: string;
  toName: string;
  onChangeLabel: (value: string) => void;
  onSave: () => void;
  onCancel: () => void;
  onDelete: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="fixed z-[220] w-[248px] rounded-ctl border border-[var(--module-accent-ring)] bg-surface-modal p-2 shadow-2xl"
      style={{ left: Math.max(8, Math.min(draft.x, window.innerWidth - 256)), top: Math.max(8, Math.min(draft.y, window.innerHeight - 132)) }}
      onClick={e => e.stopPropagation()} onMouseDown={e => e.stopPropagation()}>
      <div className="mb-1.5 flex items-center gap-1 text-tiny text-slate-400">
        <Link2 className="h-3 w-3 shrink-0 text-[var(--module-accent)]" />
        <span className="min-w-0 truncate" title={`${fromName} → ${toName}`}>{t("mindmap.linkTitle", { from: fromName, to: toName })}</span>
      </div>
      <input autoFocus value={draft.label} placeholder={t("mindmap.linkLabelPh")}
        onChange={(e) => onChangeLabel(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") { e.preventDefault(); onSave(); }
          else if (e.key === "Escape") { e.preventDefault(); onCancel(); }
        }}
        className="w-full rounded border border-white/10 bg-slate-900/80 px-2 py-1 text-caption text-slate-200 outline-none focus:border-[var(--module-accent-ring)]" />
      <div className="mt-2 flex items-center justify-between gap-1">
        <span className="text-[8px] text-slate-600">{t("mindmap.linkHint")}</span>
        <div className="flex shrink-0 items-center gap-1">
          {!draft.isNew && (
            <button type="button" className="rounded border border-red-500/30 bg-red-500/10 px-2 py-1 text-tiny text-red-300 hover:bg-red-500/20"
              onClick={onDelete}>{t("mindmap.delete")}</button>
          )}
          <button type="button" className="rounded border border-white/10 bg-white/[0.05] px-2 py-1 text-tiny text-slate-300 hover:bg-white/[0.1] hover:text-white"
            onClick={onCancel}>{t("mindmap.cancel")}</button>
          <button type="button" className="rounded bg-[var(--module-accent)] px-2 py-1 text-tiny font-semibold text-slate-950 hover:bg-[var(--module-accent-strong)]"
            onClick={onSave}>{t("mindmap.save")}</button>
        </div>
      </div>
    </div>
  );
}
