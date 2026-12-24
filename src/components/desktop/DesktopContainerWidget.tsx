import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DndContext,
  DragOverlay,
  PointerSensor,
  useSensor,
  useSensors,
  type DragEndEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import { useTranslation } from "react-i18next";
import { Pencil, Plus, Trash2 } from "lucide-react";
import ContainerContextMenu, { type ContainerMenuState } from "./ContainerContextMenu";
import ContainerDragPreview from "./ContainerDragPreview";
import ContainerGroupTab from "./ContainerGroupTab";
import ContainerItem from "./ContainerItem";
import ContainerToolbar from "./ContainerToolbar";
import InlineNameEditor from "./InlineNameEditor";
import { desktopApi, type DesktopItem, type WidgetProps } from "./desktopApi";
import {
  ALL_TAB,
  UNGROUPED_TAB,
  assignItem,
  createGroup,
  deleteGroup,
  parseContainerConfig,
  pruneConfig,
  renameGroup,
  reorderVisible,
  tabOfItem,
  visibleItems,
  type ContainerConfig,
} from "./containerGroups";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

/** 桌面整理容器：把桌面文件按自定义分组展示与归类（只读枚举，不移动真实文件）。 */
export default function DesktopContainerWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const config = useMemo(() => parseContainerConfig(widget.config), [widget.config]);
  const [items, setItems] = useState<DesktopItem[]>([]);
  const [icons, setIcons] = useState<Record<string, string | null>>({});
  const iconsRef = useRef<Record<string, string | null>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [tab, setTab] = useState<string>(ALL_TAB);
  const [search, setSearch] = useState("");
  const [showNewGroup, setShowNewGroup] = useState(false);
  const [newGroupName, setNewGroupName] = useState("");
  const [editingGroup, setEditingGroup] = useState<string | null>(null);
  const [editGroupName, setEditGroupName] = useState("");
  const [menu, setMenu] = useState<ContainerMenuState | null>(null);
  const [activePath, setActivePath] = useState<string | null>(null);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
  );

  const loadItems = useCallback(() => {
    desktopApi
      .listItems()
      .then((list) => {
        setItems(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.container.listItems");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(loadItems, 5000);

  useEffect(() => {
    const onFocus = () => loadItems();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadItems]);

  useEffect(() => {
    iconsRef.current = icons;
  }, [icons]);

  // 懒加载图标：每轮取一批（24 个），直到全部取完；失败时回退内置图标
  useEffect(() => {
    const missing = items
      .map((item) => item.path)
      .filter((path) => !(path in iconsRef.current));
    if (missing.length === 0) return;
    let disposed = false;
    desktopApi
      .getItemIcons(missing.slice(0, 24))
      .then((batch) => {
        if (disposed) return;
        const patch: Record<string, string | null> = {};
        for (const row of batch) patch[row.path] = row.icon;
        setIcons((prev) => ({ ...prev, ...patch }));
      })
      .catch((err) => reportInvokeError(err, "desktop.container.icons"));
    return () => {
      disposed = true;
    };
  }, [items, icons]);

  // 刷新后清理配置里已不存在的桌面项路径（仅当列表成功读取且非空时）
  useEffect(() => {
    if (items.length === 0) return;
    const existing = new Set(items.map((item) => item.path));
    const pruned = pruneConfig(config, existing);
    if (pruned === config) return;
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, ...pruned })
      .catch((err) => reportInvokeError(err, "desktop.container.pruneConfig"));
  }, [items, config, widget.id, widget.config]);

  const saveConfig = useCallback(
    (next: ContainerConfig) => {
      desktopApi
        .updateWidgetConfig(widget.id, {
          ...widget.config,
          groups: next.groups,
          assignments: next.assignments,
          order: next.order,
        })
        .catch((err) =>
          reportInvokeError(err, {
            context: "desktop.container.saveConfig",
            notify: true,
            message: t("desktop.container.saveFailed"),
          }),
        );
    },
    [widget.id, widget.config, t],
  );

  const visible = useMemo(() => visibleItems(items, config, tab, search), [items, config, tab, search]);
  const counts = useMemo(() => {
    const map: Record<string, number> = { [ALL_TAB]: items.length, [UNGROUPED_TAB]: 0 };
    for (const group of config.groups) map[group.id] = 0;
    for (const item of items) {
      const itemTab = tabOfItem(config, item.path);
      map[itemTab] = (map[itemTab] ?? 0) + 1;
    }
    return map;
  }, [items, config]);

  const activeGroup = config.groups.find((group) => group.id === tab) ?? null;

  const openItem = useCallback(
    (item: DesktopItem) => {
      desktopApi.openItem(item.path).catch((err) =>
        reportInvokeError(err, {
          context: "desktop.container.openItem",
          notify: true,
          message: t("desktop.container.openFailed"),
        }),
      );
    },
    [t],
  );

  const revealItem = useCallback(
    (item: DesktopItem) => {
      setMenu(null);
      desktopApi.revealItem(item.path).catch((err) =>
        reportInvokeError(err, {
          context: "desktop.container.revealItem",
          notify: true,
          message: t("desktop.container.openFailed"),
        }),
      );
    },
    [t],
  );

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMenu(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  // 活动的自定义分组被删除时回到「全部」
  useEffect(() => {
    if (tab !== ALL_TAB && tab !== UNGROUPED_TAB && !config.groups.some((g) => g.id === tab)) {
      setTab(ALL_TAB);
    }
  }, [tab, config.groups]);

  const submitNewGroup = () => {
    const next = createGroup(config, newGroupName);
    if (next !== config) saveConfig(next);
    setNewGroupName("");
    setShowNewGroup(false);
  };

  const submitRename = () => {
    if (!editingGroup) return;
    const next = renameGroup(config, editingGroup, editGroupName);
    if (next !== config) saveConfig(next);
    setEditingGroup(null);
    setEditGroupName("");
  };

  const removeActiveGroup = () => {
    if (!activeGroup) return;
    const next = deleteGroup(config, activeGroup.id);
    if (next !== config) saveConfig(next);
    setTab(ALL_TAB);
  };

  const handleDragStart = (event: DragStartEvent) => {
    const path = event.active.data.current?.path;
    setActivePath(typeof path === "string" ? path : null);
    setMenu(null);
  };

  const handleDragEnd = (event: DragEndEvent) => {
    setActivePath(null);
    const dragPath = event.active.data.current?.path;
    if (typeof dragPath !== "string" || !event.over) return;
    const overId = String(event.over.id);
    if (overId.startsWith("group:")) {
      const gid = overId.slice("group:".length);
      if (gid === ALL_TAB) return;
      const next = assignItem(config, dragPath, gid === UNGROUPED_TAB ? null : gid);
      if (next !== config) saveConfig(next);
      return;
    }
    if (overId.startsWith("drop:")) {
      const targetPath = overId.slice("drop:".length);
      if (targetPath === dragPath) return;
      const order = reorderVisible(
        config.order,
        visible.map((item) => item.path),
        dragPath,
        targetPath,
      );
      saveConfig({ ...config, order });
    }
  };

  const moveToGroup = (item: DesktopItem, groupId: string | null) => {
    setMenu(null);
    const next = assignItem(config, item.path, groupId);
    if (next !== config) saveConfig(next);
  };

  const activeItem = activePath ? items.find((item) => item.path === activePath) ?? null : null;

  const openDesktopDir = () => {
    desktopApi.openDesktopDir().catch((err) =>
      reportInvokeError(err, {
        context: "desktop.container.openDesktopDir",
        notify: true,
        message: t("desktop.openDesktopFailed"),
      }),
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1 overflow-x-auto pt-1.5">
        <ContainerGroupTab
          tabId={ALL_TAB}
          label={t("desktop.container.tabAll")}
          active={tab === ALL_TAB}
          count={counts[ALL_TAB]}
          onClick={() => setTab(ALL_TAB)}
        />
        <ContainerGroupTab
          tabId={UNGROUPED_TAB}
          label={t("desktop.container.tabUngrouped")}
          active={tab === UNGROUPED_TAB}
          count={counts[UNGROUPED_TAB]}
          onClick={() => setTab(UNGROUPED_TAB)}
        />
        {config.groups.map((group) => (
          <ContainerGroupTab
            key={group.id}
            tabId={group.id}
            label={group.name}
            active={tab === group.id}
            count={counts[group.id] ?? 0}
            onClick={() => setTab(group.id)}
          />
        ))}
        {showNewGroup ? (
          <InlineNameEditor
            value={newGroupName}
            onChange={setNewGroupName}
            placeholder={t("desktop.container.groupNamePlaceholder")}
            confirmLabel={t("desktop.container.confirm")}
            cancelLabel={t("desktop.container.cancel")}
            onConfirm={submitNewGroup}
            onCancel={() => {
              setShowNewGroup(false);
              setNewGroupName("");
            }}
          />
        ) : (
          <button
            type="button"
            title={t("desktop.container.newGroup")}
            aria-label={t("desktop.container.newGroup")}
            onClick={() => setShowNewGroup(true)}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        )}
        {activeGroup && editingGroup !== activeGroup.id && (
          <>
            <button
              type="button"
              title={t("desktop.container.renameGroup")}
              aria-label={t("desktop.container.renameGroup")}
              onClick={() => {
                setEditingGroup(activeGroup.id);
                setEditGroupName(activeGroup.name);
              }}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
            >
              <Pencil className="h-3 w-3" />
            </button>
            <button
              type="button"
              title={t("desktop.container.deleteGroup")}
              aria-label={t("desktop.container.deleteGroup")}
              onClick={removeActiveGroup}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-rose-300 hover:bg-rose-500/20"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          </>
        )}
        {activeGroup && editingGroup === activeGroup.id && (
          <InlineNameEditor
            value={editGroupName}
            onChange={setEditGroupName}
            placeholder={t("desktop.container.groupNamePlaceholder")}
            confirmLabel={t("desktop.container.confirm")}
            cancelLabel={t("desktop.container.cancel")}
            onConfirm={submitRename}
            onCancel={() => setEditingGroup(null)}
          />
        )}
      </div>

      <ContainerToolbar
        search={search}
        onSearchChange={setSearch}
        onRefresh={loadItems}
        onOpenDesktopDir={openDesktopDir}
      />

      <div
        className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto"
        onClick={() => setMenu(null)}
      >
        {error && items.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-caption text-slate-400">
            <span>{t("desktop.container.refreshFailed")}</span>
            <button type="button" onClick={loadItems} className="ui-btn px-2 h-6 text-tiny">
              {t("desktop.refresh")}
            </button>
          </div>
        ) : loading && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.container.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.container.empty")}
          </div>
        ) : visible.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {tab === ALL_TAB && search.trim() ? t("desktop.container.noMatch") : t("desktop.container.empty")}
          </div>
        ) : (
          <DndContext sensors={sensors} onDragStart={handleDragStart} onDragEnd={handleDragEnd}>
            <div className="flex flex-wrap content-start gap-0.5 pt-0.5">
              {visible.map((item) => (
                <ContainerItem
                  key={item.path}
                  item={item}
                  icon={icons[item.path]}
                  groupName={
                    tab === ALL_TAB
                      ? config.groups.find((group) => group.id === config.assignments[item.path])?.name
                      : undefined
                  }
                  onOpen={openItem}
                  onContextMenu={(target, x, y) => setMenu({ item: target, x, y })}
                />
              ))}
            </div>
            <DragOverlay dropAnimation={null}>
              <ContainerDragPreview
                item={activeItem}
                icon={activeItem ? icons[activeItem.path] : null}
              />
            </DragOverlay>
          </DndContext>
        )}
      </div>

      <div className="flex shrink-0 items-center justify-between text-micro text-slate-500">
        <span>{t("desktop.container.dragHint")}</span>
        <span>{t("desktop.container.count", { count: visible.length })}</span>
      </div>

      {menu && (
        <ContainerContextMenu
          menu={menu}
          config={config}
          onOpen={(item) => {
            setMenu(null);
            openItem(item);
          }}
          onReveal={revealItem}
          onMove={moveToGroup}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}
