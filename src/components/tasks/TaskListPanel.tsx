import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ListTree, Plus, Search, X } from "lucide-react";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { TaskTreePanel } from "./TaskTreePanel";
import { TaskDetailPanel } from "./TaskDetailPanel";
import { TaskEditorModal, type TaskEditorSaveValues } from "./TaskEditorModal";
import { onOpenTaskRequest } from "./openTask";
import type { TaskFilter } from "./taskTree";
import { tasksApi, type TaskDetail, type TaskItem, type TaskStatus } from "./types";

const FILTERS: Array<{ value: TaskFilter; labelKey: string }> = [
  { value: "default", labelKey: "taskPlan.filterDefault" },
  { value: "not_started", labelKey: "taskPlan.statusNotStarted" },
  { value: "completed", labelKey: "taskPlan.statusCompleted" },
  { value: "archived", labelKey: "taskPlan.statusArchived" },
  { value: "all", labelKey: "taskPlan.filterAll" },
];

export default function TaskListPanel() {
  const { t } = useTranslation();
  const [tasks, setTasks] = useState<TaskItem[]>([]);
  const [detail, setDetail] = useState<TaskDetail | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [filter, setFilter] = useState<TaskFilter>("default");
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(true);
  const [detailLoading, setDetailLoading] = useState(false);
  const [err, setErr] = useState("");
  const [deleteTarget, setDeleteTarget] = useState<TaskItem | null>(null);
  const [modal, setModal] = useState<{
    task: TaskItem | null;
    parentId: string | null;
  } | null>(null);
  const selectedIdRef = useRef<string | null>(null);
  selectedIdRef.current = selectedId;
  const initRef = useRef(false);

  const notifyError = useCallback(
    (context: string, e: unknown) => {
      const raw = reportInvokeError(e, { context });
      setErr(`${t("taskPlan.loadFailedShort")}: ${raw.replace(/^Error:\s*/, "")}`);
    },
    [t],
  );

  const loadDetail = useCallback(
    async (id: string | null) => {
      if (!id) {
        setDetail(null);
        return;
      }
      setDetailLoading(true);
      try {
        const d = await tasksApi.getDetail(id);
        if (selectedIdRef.current === id) setDetail(d);
      } catch (e) {
        notifyError("tasks.getDetail", e);
      } finally {
        setDetailLoading(false);
      }
    },
    [notifyError],
  );

  const refresh = useCallback(
    async (nextSelectedId?: string | null) => {
      try {
        const list = await tasksApi.listAll();
        setTasks(list);
        setErr("");
        let target = nextSelectedId !== undefined ? nextSelectedId : selectedIdRef.current;
        if (target && !list.some((item) => item.id === target)) target = null;
        if (!target && list.length > 0) target = list.find((i) => i.status !== "archived")?.id ?? list[0].id;
        setSelectedId(target);
        selectedIdRef.current = target;
        await loadDetail(target);
      } catch (e) {
        notifyError("tasks.listAll", e);
      } finally {
        setLoading(false);
      }
    },
    [loadDetail, notifyError],
  );

  // 桌面组件点了某个任务：清掉会挡住它的筛选，刷新后选中。须写在初始化之前 ——
  // 首次加载时只记下选中项，由下面的初始化统一读取。
  useEffect(
    () =>
      onOpenTaskRequest((id) => {
        setFilter("default");
        setSearch("");
        selectedIdRef.current = id;
        setSelectedId(id);
        if (initRef.current) void refresh(id);
      }),
    [refresh],
  );

  useEffect(() => {
    if (initRef.current) return;
    initRef.current = true;
    tasksApi
      .init()
      .then(() => refresh())
      .catch((e) => {
        notifyError("tasks.init", e);
        setLoading(false);
      });
  }, [refresh, notifyError]);

  const selectTask = useCallback(
    (id: string) => {
      setSelectedId(id);
      selectedIdRef.current = id;
      void loadDetail(id);
    },
    [loadDetail],
  );

  const filterCount = (value: TaskFilter) =>
    tasks.filter((task) => {
      if (value === "all") return true;
      if (value === "default") return task.status !== "archived";
      return task.status === value;
    }).length;

  const changeStatus = async (task: TaskItem, status: TaskStatus) => {
    try {
      await tasksApi.setStatus(task.id, status);
      await refresh();
    } catch (e) {
      notifyError("tasks.setStatus", e);
    }
  };

  const handleSaveModal = async (values: TaskEditorSaveValues) => {
    const target = modal?.task ?? null;
    if (target) {
      if (target.title !== values.title) await tasksApi.updateTitle(target.id, values.title);
      if ((target.parentId ?? null) !== values.parentId) await tasksApi.setParent(target.id, values.parentId);
      if ((target.scheduledDate ?? null) !== values.scheduledDate) {
        await tasksApi.setDate(target.id, values.scheduledDate);
      }
      if (target.status !== values.status) await tasksApi.setStatus(target.id, values.status);
      if ((target.color ?? null) !== values.color) await tasksApi.setColor(target.id, values.color);
      setModal(null);
      await refresh(target.id);
    } else {
      const created = await tasksApi.create({
        title: values.title,
        parentId: values.parentId,
        scheduledDate: values.scheduledDate,
      });
      if (values.status !== "not_started") await tasksApi.setStatus(created.id, values.status);
      if (values.color) await tasksApi.setColor(created.id, values.color);
      setModal(null);
      if (filter === "archived" || filter === "completed") setFilter("default");
      await refresh(created.id);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col bg-[var(--color-surface-page)] text-slate-100">
      <header className="flex shrink-0 flex-wrap items-center gap-3 px-4 pb-3 pt-4">
        <div className="flex items-center gap-2">
          <ListTree className="h-5 w-5 text-[var(--module-accent)]" />
          <h1 className="text-lg font-semibold">{t("taskPlan.title")}</h1>
        </div>

        <div className="flex flex-wrap items-center gap-1 rounded-ctl border border-white/10 bg-white/[0.03] p-1">
          {FILTERS.map((f) => {
            const active = filter === f.value;
            return (
              <button
                key={f.value}
                type="button"
                aria-pressed={active}
                onClick={() => setFilter(f.value)}
                className={`flex items-center gap-1.5 rounded-ctl px-2.5 py-1 text-tiny transition-colors ${
                  active ? "bg-[var(--module-accent)] text-white" : "text-slate-300 hover:bg-white/5"
                }`}
              >
                {t(f.labelKey)}
                <span className={`rounded px-1 text-micro tabular-nums ${active ? "bg-black/20" : "bg-white/10 text-slate-400"}`}>
                  {filterCount(f.value)}
                </span>
              </button>
            );
          })}
        </div>

        <div className="relative ml-auto flex items-center gap-2">
          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("taskPlan.searchPlaceholder")}
              className="ui-input h-8 w-52 pl-8 pr-7 text-tiny"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                aria-label={t("taskPlan.clearSearch")}
                className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-slate-400 hover:text-slate-200"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>
          <button
            type="button"
            onClick={() => setModal({ task: null, parentId: null })}
            className="ui-btn ui-btn-primary flex h-8 items-center gap-1 px-3 text-caption"
          >
            <Plus className="h-4 w-4" />
            {t("taskPlan.newTask")}
          </button>
        </div>
      </header>

      {err && (
        <div className="mx-4 mb-2 shrink-0 rounded-ctl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-tiny text-rose-200">
          {err}
        </div>
      )}

      <div className="flex min-h-0 flex-1 gap-3 px-4 pb-4">
        <div className="w-[360px] min-w-[260px] max-w-[45%] shrink-0">
          {loading ? (
            <div className="flex h-full items-center justify-center rounded-card border border-white/10 text-caption text-slate-500">
              {t("taskPlan.loading")}
            </div>
          ) : (
            <TaskTreePanel
              tasks={tasks}
              selectedId={selectedId}
              filter={filter}
              search={search}
              onSelect={selectTask}
              onToggleStatus={(task) =>
                void changeStatus(
                  task,
                  task.status === "completed" || task.status === "archived" ? "not_started" : "completed",
                )
              }
              onQuickCreate={(title) =>
                void (async () => {
                  try {
                    const created = await tasksApi.create({ title, parentId: null });
                    if (filter === "archived" || filter === "completed") setFilter("default");
                    await refresh(created.id);
                  } catch (e) {
                    notifyError("tasks.create", e);
                  }
                })()
              }
              onAddChild={(parent) => setModal({ task: null, parentId: parent.id })}
              onEdit={(task) => setModal({ task, parentId: task.parentId })}
              onToggleArchive={(task) =>
                void changeStatus(task, task.status === "archived" ? "not_started" : "archived")
              }
              onDelete={(task) => setDeleteTarget(task)}
            />
          )}
        </div>

        <div className="min-w-0 flex-1">
          <TaskDetailPanel
            tasks={tasks}
            detail={detail && detail.task.id === selectedId ? detail : null}
            loading={detailLoading}
            onSelectTask={selectTask}
            onAddSubtask={(parent) => setModal({ task: null, parentId: parent.id })}
            onEditTask={(task) => setModal({ task, parentId: task.parentId })}
            onDeleteTask={(task) => setDeleteTarget(task)}
            onStatusChange={(status) => detail && void changeStatus(detail.task, status)}
            onDateChange={(date) => {
              if (!detail) return;
              void (async () => {
                try {
                  await tasksApi.setDate(detail.task.id, date);
                  await refresh();
                } catch (e) {
                  notifyError("tasks.setDate", e);
                }
              })();
            }}
            onDetailChanged={() => void refresh()}
          />
        </div>
      </div>

      {modal && (
        <TaskEditorModal
          task={modal.task}
          initialParentId={modal.parentId}
          tasks={tasks}
          onClose={() => setModal(null)}
          onSave={handleSaveModal}
        />
      )}

      <ConfirmDialog
        open={!!deleteTarget}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          const target = deleteTarget;
          setDeleteTarget(null);
          if (!target) return;
          void (async () => {
            try {
              await tasksApi.remove(target.id);
              await refresh();
            } catch (e) {
              notifyError("tasks.delete", e);
            }
          })();
        }}
        title={t("taskPlan.deleteTitle")}
        desc={deleteTarget ? t("taskPlan.deleteDesc", { title: deleteTarget.title }) : ""}
        confirmText={t("taskPlan.delete")}
        cancelText={t("taskPlan.cancel")}
        danger
      />
    </div>
  );
}
