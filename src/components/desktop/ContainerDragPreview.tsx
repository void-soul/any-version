import type { DesktopItem } from "./desktopApi";

interface Props {
  item: DesktopItem | null;
  icon?: string | null;
}

/** 拖拽跟随预览：显示桌面项图标与名称。 */
export default function ContainerDragPreview({ item, icon }: Props) {
  if (!item) return null;
  return (
    <div className="flex w-16 flex-col items-center gap-1 rounded-card bg-[var(--color-surface-panel)] px-1 py-1.5 shadow-xl ring-1 ring-white/15">
      <span className="flex h-9 w-9 items-center justify-center">
        {icon ? <img src={icon} alt="" className="h-9 w-9 object-contain" /> : null}
      </span>
      <span className="line-clamp-2 w-full break-all text-center text-micro leading-tight text-slate-200">
        {item.name}
      </span>
    </div>
  );
}
