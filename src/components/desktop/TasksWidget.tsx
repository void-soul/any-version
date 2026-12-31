import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  BookOpenText,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  Circle,
  CircleAlert,
  Flag,
  Plus,
  RefreshCw,
} from "lucide-react";
import { desktopApi } from "./desktopApi";
import { openModuleSafely } from "./widgetUtils";
import { clearOpenRequest, requestOpenTask } from "../tasks/openTask";
import { buildVisibleRows, collectCollapsibleIds, type OutlineRow } from "../tasks/taskTree";
import { taskRowStyle } from "../tasks/taskColor";
import { tasksApi, todayStr, type TaskItem } from "../tasks/types";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

/** 每级缩进（组件较窄，比任务模块的 18px 更紧凑） */
const INDENT = 14;

/** 任务小组件：与任务计划模块一致的树形结构（不含归档），支持勾选、快速新增、点击打开详情。 */
export default function TasksWidget() {
  const { t } = useTranslation();
  const [tasks, setTasks] = useState<TaskItem[]>([]);
  const [collapsedIds, setCollapsedIds] = useState<Set<string>>(() => new Set());
  const [newTitle, setNewTitle] = useState("");
  const [creating, setCreating] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);
  const today = todayStr();

  const refresh = useCallback(() => {
    tasksApi
      .listAll()
      .then((list) => {
        setTasks(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.tasks.listAll");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 20000);

  const rows = useMemo(
    () => buildVisibleRows(tasks, { filter: "default", collapsedIds }),
    [tasks, collapsedIds],
  );
  const isOverdue = (task: TaskItem) =>
    task.status === "not_started" && !!task.scheduledDate && task.scheduledDate < today;
  const pendingCount = tasks.filter((task) => task.status === "not_started").length;
  const overdueCount = tasks.filter(isOverdue).length;

  const collapsibleIds = useMemo(() => collectCollapsibleIds(tasks), [tasks]);
  const allCollapsed =
    collapsibleIds.length > 0 && collapsibleIds.every((id) => collapsedIds.has(id));

  const toggleCollapse = (id: string) => {
    setCollapsedIds((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };

  const toggleAll = () => {
    setCollapsedIds(allCollapsed ? new Set() : new Set(collapsibleIds));
  };

  const toggle = (task: TaskItem) => {
    if (busyId) return;
    setBusyId(task.id);
    tasksApi
      .setStatus(task.id, task.status === "not_started" ? "completed" : "not_started")
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.tasks.setStatus",
          notify: true,
          message: t("desktop.tasks.updateFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const createTask = () => {
    const title = newTitle.trim();
    if (!title || creating) return;
    setCreating(true);
    tasksApi
      .create({ title })
      .then(() => {
        setNewTitle("");
        refresh();
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.tasks.create",
          notify: true,
          message: t("desktop.tasks.createFailed"),
        }),
      )
      .finally(() => setCreating(false));
  };

  const openTasks = () =>
    openModuleSafely("tasks", "desktop.tasks.open", t("desktop.openModuleFailed"));

  const openDetail = (task: TaskItem) => {
    requestOpenTask(task.id);
    desktopApi.openModule("tasks").catch((err) => {
      clearOpenRequest();
      reportInvokeError(err, {
        context: "desktop.tasks.openDetail",
        notify: true,
        message: t("desktop.openModuleFailed"),
      });
    });
  };

  const renderRow = ({ task, depth, hasChildren, childCount, contextOnly }: OutlineRow) => {
    const done = task.status === "completed";
    const collapsed = collapsedIds.has(task.id);
    const foldLabel = collapsed ? t("taskPlan.expand") : t("taskPlan.collapse");
    const statusLabel =
      task.status === "not_started" ? t("desktop.tasks.complete") : t("desktop.tasks.reopen");
    return (
      <div
        data-ctx-row
        key={task.id}
        className={`relative flex h-7 items-center gap-1 rounded-ctl pr-1.5 transition-colors hover:bg-white/5 ${
          contextOnly ? "opacity-60" : ""
        }`}
        style={{ paddingLeft: depth * INDENT, ...taskRowStyle(task.color) }}
      >
        {/* 竖向父子引导线 */}
        {Array.from({ length: depth }, (_, level) => (
          <span
            key={level}
            aria-hidden="true"
            className="pointer-events-none absolute inset-y-0 w-px bg-white/10"
            style={{ left: level * INDENT + 8 }}
          />
        ))}
        {hasChildren ? (
          <button
            type="button"
            aria-expanded={!collapsed}
            aria-label={foldLabel}
            title={foldLabel}
            onClick={() => toggleCollapse(task.id)}
            className="flex h-5 w-4 shrink-0 items-center justify-center rounded text-slate-400 hover:bg-white/10 hover:text-slate-100"
          >
            {collapsed ? <ChevronRight className="h-3 w-3" /> : <ChevronDown className="h-3 w-3" />}
          </button>
        ) : (
          <span className="w-4 shrink-0" aria-hidden="true" />
        )}
        <button
          type="button"
          aria-label={statusLabel}
          title={statusLabel}
          disabled={busyId === task.id}
          onClick={() => toggle(task)}
          className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full transition-colors ${
            done ? "text-emerald-300 hover:bg-emerald-500/20" : "text-slate-500 hover:text-emerald-300"
          }`}
        >
          {done ? (
            <span className="flex h-3.5 w-3.5 items-center justify-center rounded-full bg-emerald-400 text-slate-950">
              <Check className="h-2.5 w-2.5 stroke-[3]" />
            </span>
          ) : (
            <Circle className="h-3.5 w-3.5" />
          )}
        </button>
        <button
          type="button"
          onClick={() => openDetail(task)}
          aria-label={t("desktop.tasks.openDetail", { title: task.title })}
          title={task.title}
          className={`h-full min-w-0 flex-1 truncate text-left text-caption hover:text-white ${
            done ? "text-slate-500 line-through" : "text-slate-200"
          }`}
        >
          {task.title}
        </button>
        {childCount > 0 && (
          <span
            title={t("taskPlan.subtasksCount", { count: childCount })}
            className="shrink-0 rounded bg-white/5 px-1 text-micro tabular-nums text-slate-400"
          >
            {childCount}
          </span>
        )}
        {task.milestoneCount > 0 && (
          <span
            title={t("taskPlan.milestoneCountTitle", { count: task.milestoneCount })}
            data-milestone-count={task.milestoneCount}
            className="flex shrink-0 items-center gap-0.5 rounded bg-amber-500/10 px-1 text-micro tabular-nums text-amber-300"
          >
            <Flag className="h-2.5 w-2.5" />
            {task.milestoneCount}
          </span>
        )}
        {task.noteCount > 0 && (
          <span
            title={t("taskPlan.notesCount", { count: task.noteCount })}
            data-note-count={task.noteCount}
            className="flex shrink-0 items-center gap-0.5 rounded bg-white/5 px-1 text-micro tabular-nums text-slate-400"
          >
            <BookOpenText className="h-3 w-3" />
            {task.noteCount}
          </span>
        )}
        {task.scheduledDate && (
          <span
            title={task.scheduledDate}
            className={`shrink-0 rounded px-1 text-micro tabular-nums ${
              isOverdue(task) ? "bg-rose-500/15 text-rose-300" : "bg-white/5 text-slate-400"
            }`}
          >
            {task.scheduledDate.slice(5)}
          </span>
        )}
      </div>
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center justify-between gap-2 py-1.5">
        <div className="flex min-w-0 items-center gap-1.5 text-tiny text-slate-400">
          <span>{t("desktop.tasks.pending")}</span>
          <span className="rounded bg-white/10 px-1.5 font-semibold text-slate-200">{pendingCount}</span>
          {overdueCount > 0 && (
            <span
              title={t("desktop.tasks.overdue")}
              className="flex items-center gap-1 rounded bg-rose-500/15 px-1.5 text-rose-300"
            >
              <CircleAlert className="h-3 w-3 shrink-0" />
              {overdueCount}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            disabled={collapsibleIds.length === 0}
            onClick={toggleAll}
            title={allCollapsed ? t("taskPlan.expandAll") : t("taskPlan.collapseAll")}
            aria-label={allCollapsed ? t("taskPlan.expandAll") : t("taskPlan.collapseAll")}
            className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200 disabled:opacity-40"
          >
            {allCollapsed ? (
              <ChevronsUpDown className="h-3.5 w-3.5" />
            ) : (
              <ChevronsDownUp className="h-3.5 w-3.5" />
            )}
          </button>
          <button
            type="button"
            title={t("desktop.refresh")}
            aria-label={t("desktop.refresh")}
            onClick={refresh}
            className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={openTasks}
            className="rounded-ctl px-1.5 h-6 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            {t("desktop.tasks.openTasks")}
          </button>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-1.5 pb-1.5">
        <input
          value={newTitle}
          onChange={(event) => setNewTitle(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              createTask();
            }
          }}
          placeholder={t("desktop.tasks.addPlaceholder")}
          aria-label={t("desktop.tasks.addPlaceholder")}
          className="ui-input h-7 min-w-0 flex-1 px-2 text-tiny"
        />
        <button
          type="button"
          disabled={creating || !newTitle.trim()}
          title={t("desktop.tasks.add")}
          aria-label={t("desktop.tasks.add")}
          onClick={createTask}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10 disabled:opacity-40"
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && tasks.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.tasks.loadFailed")}
          </div>
        ) : loading && tasks.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : rows.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.tasks.emptyAll")}
          </div>
        ) : (
          rows.map(renderRow)
        )}
      </div>
    </div>
  );
}
