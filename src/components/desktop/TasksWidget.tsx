import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, CircleAlert, Plus, RefreshCw } from "lucide-react";
import { desktopApi } from "./desktopApi";
import {
  tasksApi,
  todayStr,
  type TaskItem,
  type TaskPriority,
} from "../tasks/types";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

type TaskView = "today" | "all";

const PRIORITY_RANK: Record<TaskPriority, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
};

const PRIORITY_CLASS: Record<TaskPriority, string> = {
  urgent: "bg-rose-500/20 text-rose-300",
  high: "bg-amber-500/20 text-amber-300",
  medium: "bg-sky-500/20 text-sky-300",
  low: "bg-slate-500/20 text-slate-400",
};

const PRIORITY_KEY: Record<TaskPriority, string> = {
  urgent: "desktop.tasks.priorityUrgent",
  high: "desktop.tasks.priorityHigh",
  medium: "desktop.tasks.priorityMedium",
  low: "desktop.tasks.priorityLow",
};

function isActiveTask(task: TaskItem): boolean {
  return task.status !== "deleted" && task.status !== "abandoned" && !task.archived;
}

/** 任务小组件：展示今日/全部任务与逾期项，支持勾选完成与快速新增。 */
export default function TasksWidget() {
  const { t } = useTranslation();
  const [tasks, setTasks] = useState<TaskItem[]>([]);
  const [view, setView] = useState<TaskView>("today");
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

  const compare = useCallback(
    (a: TaskItem, b: TaskItem) =>
      PRIORITY_RANK[a.priority] - PRIORITY_RANK[b.priority] || a.sortOrder - b.sortOrder,
    [],
  );

  const visible = useMemo(() => {
    const todayList: TaskItem[] = [];
    const overdueList: TaskItem[] = [];
    const allList: TaskItem[] = [];
    for (const task of tasks) {
      if (!isActiveTask(task)) continue;
      allList.push(task);
      if (task.scheduledDate === today) {
        todayList.push(task);
      } else if (task.scheduledDate && task.scheduledDate < today && task.status !== "completed") {
        overdueList.push(task);
      }
    }
    overdueList.sort(
      (a, b) => (a.scheduledDate ?? "").localeCompare(b.scheduledDate ?? "") || compare(a, b),
    );
    todayList.sort(compare);
    allList.sort(
      (a, b) =>
        (a.scheduledDate ?? "9999-99-99").localeCompare(b.scheduledDate ?? "9999-99-99") ||
        compare(a, b),
    );
    return { todayList, overdueList, allList };
  }, [tasks, today, compare]);

  const toggle = (task: TaskItem) => {
    if (busyId) return;
    setBusyId(task.id);
    const done = task.status === "completed";
    tasksApi
      .setProgress(task.id, { progress: done ? 0 : 100 })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.tasks.setProgress",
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
      .create({ title, scheduledDate: today, priority: "medium" })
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

  const openTasks = () => {
    desktopApi.openModule("tasks").catch((err) => reportInvokeError(err, "desktop.tasks.open"));
  };

  const pendingToday = visible.todayList.filter((task) => task.status !== "completed").length;

  const renderTask = (task: TaskItem, showDate: boolean) => {
    const done = task.status === "completed";
    const inProgress = task.status === "in_progress" && task.progress > 0 && task.progress < 100;
    return (
      <div
        key={task.id}
        className="group flex items-center gap-2 rounded-ctl px-1.5 py-1 transition-colors hover:bg-white/5"
      >
        <button
          type="button"
          aria-label={done ? t("desktop.tasks.reopen") : t("desktop.tasks.complete")}
          title={done ? t("desktop.tasks.reopen") : t("desktop.tasks.complete")}
          disabled={busyId === task.id}
          onClick={() => toggle(task)}
          className={`flex h-4 w-4 shrink-0 items-center justify-center rounded border transition-colors ${
            done
              ? "border-emerald-400 bg-emerald-500/25 text-emerald-300"
              : "border-white/20 text-transparent hover:border-emerald-400/70"
          }`}
        >
          <Check className="h-3 w-3" />
        </button>
        <span
          className={`min-w-0 flex-1 truncate text-caption ${
            done ? "text-slate-500 line-through" : "text-slate-200"
          }`}
          title={task.title}
        >
          {task.title}
        </span>
        {inProgress && (
          <span className="shrink-0 text-micro tabular-nums text-[var(--module-accent,#ff2d95)]">
            {task.progress}%
          </span>
        )}
        {showDate && (
          <span className="shrink-0 rounded bg-white/5 px-1 text-micro tabular-nums text-slate-400">
            {task.scheduledDate || t("desktop.tasks.noDate")}
          </span>
        )}
        <span
          className={`shrink-0 rounded px-1 text-micro ${PRIORITY_CLASS[task.priority] ?? PRIORITY_CLASS.low}`}
        >
          {t(PRIORITY_KEY[task.priority] ?? PRIORITY_KEY.low)}
        </span>
      </div>
    );
  };

  const empty =
    view === "today"
      ? visible.todayList.length === 0 && visible.overdueList.length === 0
      : visible.allList.length === 0;

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center justify-between gap-2 py-1.5">
        <div className="flex min-w-0 items-center gap-1.5 text-tiny text-slate-400">
          <div className="flex shrink-0 rounded-ctl bg-white/5 p-0.5">
            {(["today", "all"] as TaskView[]).map((value) => (
              <button
                key={value}
                type="button"
                aria-pressed={view === value}
                onClick={() => setView(value)}
                className={`rounded-ctl px-1.5 h-5 text-tiny transition-colors ${
                  view === value
                    ? "bg-[var(--module-accent,#ff2d95)] text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                {value === "today" ? t("desktop.tasks.viewToday") : t("desktop.tasks.viewAll")}
              </button>
            ))}
          </div>
          <span className="rounded bg-white/10 px-1.5 font-semibold text-slate-200">
            {pendingToday}
          </span>
          {visible.overdueList.length > 0 && (
            <span className="flex items-center gap-1 truncate rounded bg-rose-500/15 px-1.5 text-rose-300">
              <CircleAlert className="h-3 w-3 shrink-0" />
              {visible.overdueList.length}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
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
            if (event.key === "Enter") {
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
        ) : empty ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {view === "today" ? t("desktop.tasks.empty") : t("desktop.tasks.emptyAll")}
          </div>
        ) : view === "today" ? (
          <div className="flex flex-col gap-0.5">
            {visible.overdueList.length > 0 && (
              <>
                <div className="px-1.5 pt-1 text-micro font-semibold uppercase tracking-wide text-rose-300/80">
                  {t("desktop.tasks.overdue")}
                </div>
                {visible.overdueList.map((task) => renderTask(task, true))}
              </>
            )}
            {visible.todayList.length > 0 && (
              <>
                {visible.overdueList.length > 0 && (
                  <div className="px-1.5 pt-1.5 text-micro font-semibold uppercase tracking-wide text-slate-500">
                    {t("desktop.tasks.today")}
                  </div>
                )}
                {visible.todayList.map((task) => renderTask(task, false))}
              </>
            )}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {visible.allList.map((task) => renderTask(task, true))}
          </div>
        )}
      </div>
    </div>
  );
}
