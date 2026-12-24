import { useTranslation } from "react-i18next";
import { DevtoolsMenuItem } from "../shared/contextMenu";
import type { DesktopItem } from "./desktopApi";
import { UNGROUPED_TAB, tabOfItem, type ContainerConfig } from "./containerGroups";

export interface ContainerMenuState {
  item: DesktopItem;
  x: number;
  y: number;
}

interface Props {
  menu: ContainerMenuState;
  config: ContainerConfig;
  onOpen: (item: DesktopItem) => void;
  onReveal: (item: DesktopItem) => void;
  onMove: (item: DesktopItem, groupId: string | null) => void;
  onClose: () => void;
}

/** 桌面项右键菜单：打开、打开所在位置、移动分组。 */
export default function ContainerContextMenu({ menu, config, onOpen, onReveal, onMove, onClose }: Props) {
  const { t } = useTranslation();
  return (
    <div
      role="menu"
      className="fixed z-50 min-w-36 rounded-card border border-white/10 bg-[var(--color-surface-panel)] p-1 shadow-2xl"
      style={{
        left: Math.max(4, Math.min(menu.x, window.innerWidth - 168)),
        top: Math.max(4, Math.min(menu.y, window.innerHeight - 262)),
      }}
      onMouseDown={(event) => event.stopPropagation()}
      onContextMenu={(event) => event.preventDefault()}
    >
      <button
        type="button"
        onClick={() => onOpen(menu.item)}
        className="flex w-full items-center rounded-ctl px-2 py-1 text-left text-tiny text-slate-200 hover:bg-white/10"
      >
        {t("desktop.container.open")}
      </button>
      <button
        type="button"
        onClick={() => onReveal(menu.item)}
        className="flex w-full items-center rounded-ctl px-2 py-1 text-left text-tiny text-slate-200 hover:bg-white/10"
      >
        {t("desktop.container.reveal")}
      </button>
      <div className="my-1 border-t border-white/10" />
      <div className="px-2 pb-0.5 text-micro text-slate-500">
        {t("desktop.container.moveToGroup")}
      </div>
      <div className="max-h-28 overflow-y-auto">
        <button
          type="button"
          disabled={tabOfItem(config, menu.item.path) === UNGROUPED_TAB}
          onClick={() => onMove(menu.item, null)}
          className="flex w-full items-center rounded-ctl px-2 py-1 text-left text-tiny text-slate-200 hover:bg-white/10 disabled:opacity-40"
        >
          {t("desktop.container.removeFromGroup")}
        </button>
        {config.groups.map((group) => (
          <button
            key={group.id}
            type="button"
            disabled={config.assignments[menu.item.path] === group.id}
            onClick={() => onMove(menu.item, group.id)}
            className="flex w-full items-center gap-1 rounded-ctl px-2 py-1 text-left text-tiny text-slate-200 hover:bg-white/10 disabled:opacity-40"
          >
            <span className="truncate">{group.name}</span>
          </button>
        ))}
      </div>
      <DevtoolsMenuItem
        className="flex w-full items-center gap-1.5 rounded-ctl px-2 py-1 text-left text-tiny text-slate-200 hover:bg-white/10"
        onDone={onClose}
      />
    </div>
  );
}
