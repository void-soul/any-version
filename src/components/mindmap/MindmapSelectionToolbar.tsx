import { useTranslation } from "react-i18next";
import { Brackets, SquareDashed } from "lucide-react";

/** 框选多选后的浮层工具条：创建概要 / 创建外框。 */
export function MindmapSelectionToolbar({
  count,
  onSummary,
  onBoundary,
}: {
  count: number;
  onSummary: (e: React.MouseEvent<HTMLButtonElement>) => void;
  onBoundary: (e: React.MouseEvent<HTMLButtonElement>) => void;
}) {
  const { t } = useTranslation();
  if (count < 2) return null;
  return (
    <div className="absolute left-1/2 top-3 z-20 flex -translate-x-1/2 items-center gap-1 rounded-full border border-[var(--module-accent-ring)] bg-slate-900/95 px-2 py-1 shadow-xl">
      <span className="px-1 text-micro text-slate-400">{t("mindmap.selectionCount", { count })}</span>
      <button type="button" className="inline-flex items-center gap-1 rounded-full border border-emerald-400/30 bg-emerald-400/10 px-2 py-1 text-micro text-emerald-200 transition hover:bg-emerald-400/20"
        onClick={onSummary} title={t("mindmap.summaryCreate")}>
        <Brackets className="h-3 w-3" />{t("mindmap.summaryCreate")}
      </button>
      <button type="button" className="inline-flex items-center gap-1 rounded-full border border-emerald-400/30 bg-emerald-400/10 px-2 py-1 text-micro text-emerald-200 transition hover:bg-emerald-400/20"
        onClick={onBoundary} title={t("mindmap.boundaryCreate")}>
        <SquareDashed className="h-3 w-3" />{t("mindmap.boundaryCreate")}
      </button>
    </div>
  );
}
