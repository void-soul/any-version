import { useDroppable } from "@dnd-kit/core";

interface Props {
  tabId: string;
  label: string;
  active: boolean;
  count?: number;
  onClick: () => void;
}

/** 分组标签：同时是拖拽放置目标（把桌面项拖到标签上即归入该分组）。 */
export default function ContainerGroupTab({ tabId, label, active, count, onClick }: Props) {
  const { setNodeRef, isOver } = useDroppable({ id: `group:${tabId}`, data: { tabId } });
  return (
    <button
      ref={setNodeRef}
      type="button"
      onClick={onClick}
      className={`flex h-6 shrink-0 items-center gap-1 rounded-ctl px-2 text-tiny transition-colors ${
        active
          ? "bg-[var(--module-accent,#ff2d95)] text-white"
          : "bg-white/5 text-slate-300 hover:bg-white/10"
      } ${isOver ? "ring-2 ring-cyan-300/80" : ""}`}
    >
      <span className="max-w-24 truncate">{label}</span>
      {count != null && <span className="text-micro opacity-70">{count}</span>}
    </button>
  );
}
