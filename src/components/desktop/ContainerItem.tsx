import { useCallback } from "react";
import { useDraggable, useDroppable } from "@dnd-kit/core";
import { AppWindow, FileText, Folder } from "lucide-react";
import type { DesktopItem } from "./desktopApi";

interface ContainerItemProps {
  item: DesktopItem;
  icon: string | null | undefined;
  groupName?: string;
  onOpen: (item: DesktopItem) => void;
  onContextMenu: (item: DesktopItem, x: number, y: number) => void;
}

function FallbackIcon({ kind }: { kind: string }) {
  if (kind === "folder") return <Folder className="h-8 w-8 text-amber-400/80" />;
  if (kind === "shortcut") return <AppWindow className="h-8 w-8 text-sky-400/80" />;
  return <FileText className="h-8 w-8 text-slate-400/80" />;
}

/** 容器内的桌面项：可拖拽（归类/排序）、可双击打开、可右键菜单。 */
export default function ContainerItem({
  item,
  icon,
  groupName,
  onOpen,
  onContextMenu,
}: ContainerItemProps) {
  const { attributes, listeners, setNodeRef: setDragRef, isDragging } = useDraggable({
    id: `item:${item.path}`,
    data: { path: item.path },
  });
  const { setNodeRef: setDropRef, isOver } = useDroppable({
    id: `drop:${item.path}`,
    data: { path: item.path },
  });
  const setRefs = useCallback(
    (node: HTMLButtonElement | null) => {
      setDragRef(node);
      setDropRef(node);
    },
    [setDragRef, setDropRef],
  );
  return (
    <button
      ref={setRefs}
      type="button"
      {...attributes}
      {...listeners}
      onDoubleClick={(event) => {
        event.stopPropagation();
        onOpen(item);
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onContextMenu(item, event.clientX, event.clientY);
      }}
      title={item.path}
      className={`relative flex w-16 shrink-0 flex-col items-center gap-1 rounded-card px-1 py-1.5 outline-none transition-colors hover:bg-white/10 focus-visible:ring-2 focus-visible:ring-[var(--module-accent,#ff2d95)] ${
        isDragging ? "opacity-30" : ""
      } ${isOver && !isDragging ? "ring-2 ring-[var(--module-accent,#ff2d95)]" : ""}`}
    >
      <span className="flex h-9 w-9 items-center justify-center">
        {icon ? (
          <img src={icon} alt="" draggable={false} className="h-9 w-9 object-contain" />
        ) : (
          <FallbackIcon kind={item.kind} />
        )}
      </span>
      <span className="line-clamp-2 w-full break-all text-center text-micro leading-tight text-slate-300">
        {item.name}
      </span>
      {groupName && (
        <span className="max-w-full truncate text-micro text-slate-500">{groupName}</span>
      )}
    </button>
  );
}
