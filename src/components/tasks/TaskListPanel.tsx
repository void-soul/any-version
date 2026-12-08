// 标准任务列表（替代原日历视图）：左侧任务 + 子任务，右侧统计。
// 字段为内容、预计完成时间、状态、进度；已删除 / 已废弃保留在列表中，可恢复或彻底删除。

import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { DndContext, DragOverlay, KeyboardSensor, PointerSensor, closestCorners, useDraggable, useDroppable, useSensor, useSensors, type DragEndEvent, type DragStartEvent } from "@dnd-kit/core";
import { sortableKeyboardCoordinates } from "@dnd-kit/sortable";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Check, ChevronDown, ChevronRight, FolderPlus, GripVertical, Loader2, Pencil, Plus, RotateCcw, Search, Trash2, X } from "lucide-react";
import { SharedButton } from "../shared/Button";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { TaskEditorModal } from "./TaskEditorModal";
import {
  ACTIVE_STATUSES, PRIORITY_META, STATUS_META, STATUS_ORDER, progressColor,
  tasksApi, todayStr,
  type TaskFolder, type TaskItem, type TaskStatus,
} from "./types";

type Filter = TaskStatus | "all";

const STATUS_DOT: Record<TaskStatus, string> = {
  in_progress: "bg-[var(--module-accent)]",
  not_started: "bg-slate-400",
  completed: "bg-emerald-400",
  abandoned: "bg-slate-600",
  deleted: "bg-rose-400",
};

/** 固定宽度统计卡片，避免数字位数变化时右侧视图跳动 */
function StatCard({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-ctl border border-white/10 bg-white/[0.02] px-2 py-1.5">
      <div className="text-micro text-slate-500">{label}</div>
      <div className="mt-0.5 text-caption font-semibold text-slate-200">{value}</div>
    </div>
  );
}

/** 任务行拖拽源：走 dnd-kit Pointer Events，避免 WebView2 的 HTML5 禁止光标。 */
function DraggableTaskRow({ taskId, children }: { taskId: string; children: ReactNode }) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `task:${taskId}`,
    data: { type: "task", id: taskId },
  });
  return (
    <div
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      className={`touch-none ${isDragging ? "opacity-40" : ""}`}
    >
      {children}
    </div>
  );
}

/** 文件夹 / 未分组放置区。folderId 为 null 表示未分组。 */
function FolderDropZone({ folderId, children }: { folderId: string | null; children: ReactNode }) {
  const { setNodeRef, isOver } = useDroppable({
    id: folderId === null ? "folder-drop:ungrouped" : `folder-drop:${folderId}`,
    data: { type: "folder", folderId },
  });
  return (
    <section
      ref={setNodeRef}
      className={`rounded-md border px-2 py-1.5 transition ${
        isOver
          ? "border-[var(--module-accent)] bg-[var(--module-accent-soft)]"
          : "border-white/10 bg-white/[0.02]"
      }`}
    >
      {children}
    </section>
  );
}

export default function TaskListPanel() {
  const { t } = useTranslation();
  const today = todayStr();
  const [items, setItems] = useState<TaskItem[]>([]);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");
  const [editing, setEditing] = useState<TaskItem | null>(null);
  /** undefined = 不打开新建弹窗；null = 新建顶层任务；字符串 = 新建该父任务的子任务 */
  const [newParent, setNewParent] = useState<string | null | undefined>(undefined);
  const [removing, setRemoving] = useState<TaskItem | null>(null);
  const [refreshNonce, setRefreshNonce] = useState(0);
  const [folders, setFolders] = useState<TaskFolder[]>([]);
  const [collapsedFolders, setCollapsedFolders] = useState<Record<string, boolean>>({});
  const [newFolderOpen, setNewFolderOpen] = useState(false);
  const [newFolderName, setNewFolderName] = useState("");
  const [renamingFolderId, setRenamingFolderId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [removingFolder, setRemovingFolder] = useState<TaskFolder | null>(null);
  const [activeDrag, setActiveDrag] = useState<{ id: string; label: string } | null>(null);
  const justDraggedAtRef = useRef(0);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const loadEpoch = useRef(0);
  const initPromise = useRef<Promise<unknown> | null>(null);
  const mutationBusy = useRef(false);

  const load = useCallback(async () => {
    const epoch = ++loadEpoch.current;
    setLoading(true);
    try {
      if (!initPromise.current) {
        initPromise.current = tasksApi.init().catch((error) => {
          initPromise.current = null;
          throw error;
        });
      }
      await initPromise.current;
      const [list, folderList] = await Promise.all([
        tasksApi.listAll(),
        tasksApi.listFolders(),
      ]);
      if (epoch !== loadEpoch.current) return;
      setItems(list);
      setFolders(folderList);
      setErr("");
    } catch (e) {
      if (epoch === loadEpoch.current) setErr(String(e));
    } finally {
      if (epoch === loadEpoch.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
    return () => { loadEpoch.current += 1; };
  }, [load, refreshNonce]);

  const mutate = async (action: () => Promise<unknown>) => {
    if (mutationBusy.current) return;
    mutationBusy.current = true;
    try {
      await action();
      await load();
    } catch (e) {
      setErr(String(e));
    } finally {
      mutationBusy.current = false;
    }
  };

  /** 文件夹内也保留父子层级；父任务被筛掉时子任务提升为顶层。 */
  const topLevelFor = (list: TaskItem[]) => {
    const ids = new Set(list.map((item) => item.id));
    return list.filter((item) => !item.parentId || !ids.has(item.parentId));
  };

  const finishDrag = () => {
    justDraggedAtRef.current = Date.now();
    setActiveDrag(null);
  };

  const handleDragStart = (event: DragStartEvent) => {
    const data = event.active.data.current as { type?: string; id?: string } | undefined;
    if (data?.type !== "task" || !data.id) return;
    setActiveDrag({ id: data.id, label: items.find((item) => item.id === data.id)?.title ?? "" });
  };

  const handleDragEnd = (event: DragEndEvent) => {
    finishDrag();
    const data = event.active.data.current as { type?: string; id?: string } | undefined;
    const target = event.over?.data.current as { type?: string; folderId?: string | null } | undefined;
    if (data?.type !== "task" || !data.id || target?.type !== "folder") return;
    const folderId = target.folderId ?? null;
    const task = items.find((item) => item.id === data.id);
    if (!task || task.folderId === folderId) return;
    void mutate(() => tasksApi.moveToFolder(data.id!, folderId));
  };

  const submitNewFolder = () => {
    const name = newFolderName.trim();
    if (!name) return;
    setNewFolderName("");
    setNewFolderOpen(false);
    void mutate(() => tasksApi.createFolder(name));
  };

  const submitRename = (folderId: string) => {
    const name = renameValue.trim();
    setRenamingFolderId(null);
    if (!name) return;
    void mutate(() => tasksApi.updateFolder(folderId, name));
  };

  const counts = useMemo(() => {
    const map = new Map<Filter, number>([["all", items.length]]);
    for (const status of STATUS_ORDER) {
      map.set(status, items.filter((item) => item.status === status).length);
    }
    return map;
  }, [items]);

  const stats = useMemo(() => {
    const byStatus = new Map<TaskStatus, number>();
    for (const status of STATUS_ORDER) byStatus.set(status, 0);
    for (const item of items) {
      byStatus.set(item.status, (byStatus.get(item.status) ?? 0) + 1);
    }
    const inactive = (byStatus.get("deleted") ?? 0) + (byStatus.get("abandoned") ?? 0);
    const effective = items.length - inactive;
    const completed = byStatus.get("completed") ?? 0;
    const activeItems = items.filter((item) => ACTIVE_STATUSES.includes(item.status));
    const avgProgress = activeItems.length
      ? Math.round(activeItems.reduce((sum, item) => sum + item.progress, 0) / activeItems.length)
      : 0;
    return {
      byStatus,
      effective,
      active: activeItems.length,
      completionRate: effective > 0 ? Math.round((completed / effective) * 100) : 0,
      avgProgress,
      dueToday: activeItems.filter((item) => item.scheduledDate === today && item.status !== "completed").length,
      overdue: activeItems.filter((item) => item.scheduledDate && item.scheduledDate < today && item.status !== "completed").length,
    };
  }, [items, today]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((item) => {
      if (filter !== "all" && item.status !== filter) return false;
      if (!q) return true;
      return `${item.title} ${item.description} ${item.detail} ${item.tags}`
        .toLowerCase()
        .includes(q);
    });
  }, [items, filter, query]);

  const childrenByParent = useMemo(() => {
    const map = new Map<string, TaskItem[]>();
    for (const item of visible) {
      if (!item.parentId) continue;
      const list = map.get(item.parentId) ?? [];
      list.push(item);
      map.set(item.parentId, list);
    }
    return map;
  }, [visible]);

  const ungrouped = useMemo(() => {
    const folderIds = new Set(folders.map((folder) => folder.id));
    return visible.filter((item) => !item.folderId || !folderIds.has(item.folderId));
  }, [visible, folders]);

  const actionCls = "flex h-5 w-5 flex-shrink-0 items-center justify-center rounded text-slate-500 transition hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent";

  const renderTask = (task: TaskItem, depth = 0, isChild = false) => {
    const children = (childrenByParent.get(task.id) ?? []).filter(
      (child) => child.folderId === task.folderId,
    );
    const done = task.status === "completed";
    const active = ACTIVE_STATUSES.includes(task.status);
    return (
      <div key={task.id} className="min-w-0">
        <DraggableTaskRow taskId={task.id}>
          <div
          className={`grid min-w-0 grid-cols-[14px_16px_6px_minmax(0,1fr)_112px_96px_56px_40px_72px] items-center gap-2 rounded-md border border-white/5 bg-white/[0.03] px-2 py-1 transition hover:bg-white/[0.07] ${
            active ? "" : "opacity-90"
          }`}
        >
          <span
            title={t("taskPlan.dragToFolder")}
            className="flex h-4 w-3.5 cursor-grab items-center justify-center text-slate-600 hover:text-slate-300 active:cursor-grabbing"
          >
            <GripVertical className="h-3.5 w-3.5" />
          </span>
          <button
            type="button"
            title={done ? t("taskPlan.restore") : t("taskPlan.statusCompleted")}
            onClick={() => void mutate(() => tasksApi.update(task.id, {
              status: done ? "in_progress" : "completed",
              progress: done ? 50 : 100,
            }))}
            className={`flex h-4 w-4 items-center justify-center rounded border bg-white/5 transition ${
              done ? "border-emerald-400/60 bg-emerald-500/20 text-emerald-300" : "border-white/30 text-transparent hover:border-emerald-400/60"
            }`}
          >
            <Check className="h-3 w-3" />
          </button>
          <span className={`h-1.5 w-1.5 rounded-full ${PRIORITY_META[task.priority]?.dot ?? "bg-slate-500"}`} />
          <button
            type="button"
            onClick={() => {
              if (Date.now() - justDraggedAtRef.current < 300) return;
              setEditing(task);
              setNewParent(undefined);
            }}
            style={{ paddingLeft: depth * 18 }}
            className={`min-w-0 truncate text-left text-caption ${
              done ? "text-slate-500 line-through" : "text-slate-200"
            }`}
          >
            {task.title || t("taskPlan.untitled")}
            {isChild && <span className="ml-1.5 text-micro text-slate-600">· {t("taskPlan.subtask")}</span>}
          </button>
          <div className="relative h-6 w-full rounded border border-white/10 bg-white/[0.02]" title={t("taskPlan.dueLabel")} onPointerDown={(e) => e.stopPropagation()}>
            <span className="flex h-full items-center px-1.5 text-micro text-slate-400">
              {task.scheduledDate || "—"}
            </span>
            <input
              type="date"
              aria-label={t("taskPlan.dueLabel")}
              value={task.scheduledDate ?? ""}
              onChange={(e) => void mutate(() => tasksApi.update(task.id, { scheduledDate: e.target.value || null }))}
              className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
            />
          </div>
          <select
            aria-label={t("taskPlan.statusLabel")}
            value={task.status}
            onChange={(e) => void mutate(() => tasksApi.update(task.id, { status: e.target.value as TaskStatus }))}
            onPointerDown={(e) => e.stopPropagation()}
            className={`h-6 w-full rounded border border-white/10 bg-white/[0.02] px-1 text-micro ${STATUS_META[task.status].text}`}
          >
            {STATUS_ORDER.map((status) => (
              <option key={status} value={status}>{t(STATUS_META[status].key)}</option>
            ))}
          </select>
          <div className="h-1 w-full overflow-hidden rounded-full bg-white/10" title={`${task.progress}%`}>
            <div className={`h-full ${progressColor(task.progress)}`} style={{ width: `${task.progress}%` }} />
          </div>
          <span className="text-right text-micro text-slate-500">{task.progress}%</span>
          <div className="flex items-center justify-end gap-0.5" onPointerDown={(e) => e.stopPropagation()}>
            <button
              type="button"
              title={t("taskPlan.addSubtask")}
              disabled={!active}
              onClick={() => { setEditing(null); setNewParent(task.id); }}
              className={actionCls}
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              title={t("taskPlan.restore")}
              disabled={active}
              onClick={() => void mutate(() => tasksApi.update(task.id, { status: "not_started" }))}
              className={actionCls}
            >
              <RotateCcw className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              title={t("taskPlan.purge")}
              disabled={active}
              onClick={() => setRemoving(task)}
              className="flex h-5 w-5 flex-shrink-0 items-center justify-center rounded text-slate-500 transition hover:bg-rose-500/10 hover:text-rose-300 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-slate-500"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
          </div>
        </DraggableTaskRow>
        {children.map((child) => renderTask(child, depth + 1, true))}
      </div>
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden rounded-card border border-white/10">
      <div className="flex flex-wrap items-center gap-2 border-b border-white/10 bg-white/[0.02] px-3 py-2">
        <SharedButton variant="primary" onClick={() => { setEditing(null); setNewParent(null); }}>
          <Plus className="h-3.5 w-3.5" />{t("taskPlan.newTask")}
        </SharedButton>
        <SharedButton onClick={() => { setNewFolderName(""); setNewFolderOpen(true); }}>
          <FolderPlus className="h-3.5 w-3.5" />{t("taskPlan.newFolder")}
        </SharedButton>
        <div className="flex min-w-0 items-center gap-1 overflow-x-auto">
          {(["all", ...STATUS_ORDER] as Filter[]).map((value) => (
            <button
              key={value}
              type="button"
              onClick={() => setFilter(value)}
              className={`flex-shrink-0 rounded-ctl border px-2 py-1 text-tiny transition ${
                filter === value
                  ? "border-[var(--module-accent)]/50 bg-[var(--module-accent-soft)] text-white"
                  : "border-white/10 text-slate-400 hover:bg-white/5"
              }`}
            >
              {value === "all" ? t("taskPlan.filterAll") : t(STATUS_META[value].key)}
              <span className="ml-1 text-slate-500">{counts.get(value) ?? 0}</span>
            </button>
          ))}
        </div>
        <label className="ml-auto flex min-w-0 items-center gap-1">
          <Search className="h-3.5 w-3.5 flex-shrink-0 text-slate-500" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("taskPlan.searchPlaceholder")}
            className="w-44 rounded border border-white/10 bg-transparent px-2 py-1 text-tiny text-slate-200 placeholder:text-slate-600"
          />
        </label>
      </div>

      {err && (
        <div className="flex items-center gap-2 border-b border-rose-500/20 bg-rose-500/10 px-3 py-1.5 text-tiny text-rose-300">
          <AlertTriangle className="h-3.5 w-3.5 flex-shrink-0" />
          <span className="min-w-0 break-all">{err}</span>
        </div>
      )}

      <DndContext
        sensors={sensors}
        collisionDetection={closestCorners}
        onDragStart={handleDragStart}
        onDragEnd={handleDragEnd}
        onDragCancel={finishDrag}
      >
      <div className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(0,1fr)_300px]">
        <div className="min-h-0 space-y-1 overflow-auto p-2">
          {loading && (
            <div className="flex items-center gap-2 px-2 py-3 text-tiny text-slate-500">
              <Loader2 className="h-3.5 w-3.5 animate-spin" />{t("taskPlan.loading")}
            </div>
          )}
          {!loading && visible.length === 0 && folders.length === 0 && (
            <div className="px-2 py-6 text-center text-caption text-slate-600">{t("taskPlan.empty")}</div>
          )}

          {newFolderOpen && (
            <div className="flex items-center gap-2 rounded-md border border-[var(--module-accent)]/40 bg-white/[0.04] px-2 py-1.5">
              <input
                autoFocus
                value={newFolderName}
                onChange={(e) => setNewFolderName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") submitNewFolder();
                  if (e.key === "Escape") setNewFolderOpen(false);
                }}
                placeholder={t("taskPlan.newFolderPlaceholder")}
                className="min-w-0 flex-1 rounded border border-white/10 bg-transparent px-2 py-1 text-tiny text-slate-200 placeholder:text-slate-600"
              />
              <button type="button" onClick={submitNewFolder} title={t("taskPlan.save")} className={actionCls}>
                <Check className="h-3.5 w-3.5" />
              </button>
              <button type="button" onClick={() => setNewFolderOpen(false)} title={t("taskPlan.cancel")} className={actionCls}>
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}

          {folders.map((folder) => {
            const group = visible.filter((item) => item.folderId === folder.id);
            return (
              <FolderDropZone key={folder.id} folderId={folder.id}>
                <div className="flex items-center gap-2 text-caption text-slate-300">
                  <button
                    type="button"
                    title={t("taskPlan.toggleFolder")}
                    onClick={() => setCollapsedFolders((prev) => ({
                      ...prev,
                      [folder.id]: !prev[folder.id],
                    }))}
                    className="p-0.5 text-slate-500 hover:text-slate-200"
                  >
                    {collapsedFolders[folder.id]
                      ? <ChevronRight className="h-3.5 w-3.5" />
                      : <ChevronDown className="h-3.5 w-3.5" />}
                  </button>
                  {renamingFolderId === folder.id ? (
                    <>
                      <input
                        autoFocus
                        value={renameValue}
                        onChange={(e) => setRenameValue(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") submitRename(folder.id);
                          if (e.key === "Escape") setRenamingFolderId(null);
                        }}
                        className="min-w-0 flex-1 rounded border border-white/10 bg-transparent px-2 py-0.5 text-tiny text-slate-200"
                      />
                      <button type="button" onClick={() => submitRename(folder.id)} title={t("taskPlan.save")} className={actionCls}>
                        <Check className="h-3.5 w-3.5" />
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      onDoubleClick={() => { setRenamingFolderId(folder.id); setRenameValue(folder.name); }}
                      className="min-w-0 flex-1 truncate text-left font-medium"
                    >
                      {folder.name}
                    </button>
                  )}
                  <span className="text-tiny text-slate-500">{group.length}</span>
                  <button
                    type="button"
                    title={t("taskPlan.renameFolder")}
                    onClick={() => { setRenamingFolderId(folder.id); setRenameValue(folder.name); }}
                    className={actionCls}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    title={t("taskPlan.deleteFolder")}
                    onClick={() => setRemovingFolder(folder)}
                    className="flex h-5 w-5 flex-shrink-0 items-center justify-center rounded text-slate-500 transition hover:bg-rose-500/10 hover:text-rose-300"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
                {!collapsedFolders[folder.id] && (
                  <div className="mt-1 space-y-1 pl-1">
                    {topLevelFor(group).map((task) => renderTask(task))}
                  </div>
                )}
              </FolderDropZone>
            );
          })}

          <FolderDropZone folderId={null}>
            <div className="flex items-center gap-2 text-caption text-slate-400">
              <span className="h-1.5 w-1.5 rounded-full bg-slate-600" />
              <span className="flex-1">{t("taskPlan.ungrouped")}</span>
              <span className="text-tiny text-slate-500">{ungrouped.length}</span>
            </div>
            <div className="mt-1 space-y-1 pl-1">
              {topLevelFor(ungrouped).map((task) => renderTask(task))}
            </div>
          </FolderDropZone>
        </div>

        <aside className="min-h-0 overflow-auto border-t border-white/5 bg-white/[0.01] p-3 lg:border-l lg:border-t-0">
          <div className="text-caption font-semibold text-slate-300">{t("taskPlan.statsTitle")}</div>
          <div className="mt-2 grid grid-cols-2 gap-2">
            <StatCard label={t("taskPlan.statsTotal")} value={items.length} />
            <StatCard label={t("taskPlan.statsActive")} value={stats.active} />
            <StatCard label={t("taskPlan.statsDueToday")} value={stats.dueToday} />
            <StatCard label={t("taskPlan.statsOverdue")} value={stats.overdue} />
          </div>

          <div className="mt-3 rounded-ctl border border-white/10 px-2 py-2">
            <div className="flex items-center justify-between text-tiny text-slate-400">
              <span>{t("taskPlan.statsCompletion")}</span>
              <span className="font-semibold text-emerald-300">{stats.completionRate}%</span>
            </div>
            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
              <div className="h-full bg-emerald-500" style={{ width: `${stats.completionRate}%` }} />
            </div>
            <div className="mt-1 text-micro text-slate-600">{t("taskPlan.statsEffective", { count: stats.effective })}</div>
          </div>

          <div className="mt-2 rounded-ctl border border-white/10 px-2 py-2">
            <div className="flex items-center justify-between text-tiny text-slate-400">
              <span>{t("taskPlan.statsAvgProgress")}</span>
              <span className="font-semibold text-slate-200">{stats.avgProgress}%</span>
            </div>
            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
              <div className={`h-full ${progressColor(stats.avgProgress)}`} style={{ width: `${stats.avgProgress}%` }} />
            </div>
          </div>

          <div className="mt-3 space-y-1">
            {STATUS_ORDER.map((status) => (
              <button
                key={status}
                type="button"
                onClick={() => setFilter(status)}
                className={`flex w-full items-center gap-2 rounded-md px-2 py-1 text-tiny transition ${
                  filter === status ? "bg-white/10 text-white" : "text-slate-400 hover:bg-white/5"
                }`}
              >
                <span className={`h-1.5 w-1.5 flex-shrink-0 rounded-full ${STATUS_DOT[status]}`} />
                <span className="min-w-0 flex-1 truncate text-left">{t(STATUS_META[status].key)}</span>
                <span className="text-slate-500">{stats.byStatus.get(status) ?? 0}</span>
              </button>
            ))}
          </div>
        </aside>
      </div>
      <DragOverlay dropAnimation={null}>
        {activeDrag && (
          <div className="flex max-w-64 items-center gap-2 rounded border border-[var(--module-accent-ring)] bg-slate-800 px-3 py-2 text-tiny text-slate-100 shadow-lg">
            <GripVertical className="h-3.5 w-3.5 text-slate-400" />
            <span className="truncate">{activeDrag.label || t("taskPlan.untitled")}</span>
          </div>
        )}
      </DragOverlay>
      </DndContext>

      {(editing || newParent !== undefined) && (
        <TaskEditorModal
          task={editing}
          day={today}
          initialParentId={newParent ?? null}
          parentOptions={items}
          onClose={() => { setEditing(null); setNewParent(undefined); }}
          onSaved={() => {
            setEditing(null);
            setNewParent(undefined);
            setRefreshNonce((n) => n + 1);
          }}
          onRequestDelete={(task) => {
            setEditing(null);
            setNewParent(undefined);
            setRemoving(task);
          }}
        />
      )}

      <ConfirmDialog
        open={removing !== null}
        danger
        title={t("taskPlan.purgeTitle")}
        desc={t("taskPlan.purgeDesc", { title: removing?.title ?? "" })}
        confirmText={t("taskPlan.purge")}
        onCancel={() => setRemoving(null)}
        onConfirm={() => {
          const task = removing;
          setRemoving(null);
          if (!task) return;
          void mutate(() => tasksApi.remove(task.id));
        }}
      />

      <ConfirmDialog
        open={removingFolder !== null}
        danger
        title={t("taskPlan.deleteFolderTitle")}
        desc={t("taskPlan.deleteFolderDesc", { name: removingFolder?.name ?? "" })}
        confirmText={t("taskPlan.delete")}
        onCancel={() => setRemovingFolder(null)}
        onConfirm={() => {
          const folder = removingFolder;
          setRemovingFolder(null);
          if (!folder) return;
          void mutate(() => tasksApi.deleteFolder(folder.id));
        }}
      />
    </div>
  );
}
