import { useTranslation } from "react-i18next";
import { Calendar, ChevronRight, ListChecks, Pencil, Plus, Trash2 } from "lucide-react";
import { ancestorChain } from "./taskTree";
import {
  STATUS_META,
  STATUS_ORDER,
  formatDateTime,
  todayStr,
  type TaskDetail,
  type TaskItem,
  type TaskStatus,
} from "./types";
import { TaskNotesSection } from "./TaskNotesSection";
import { TaskStepsSection } from "./TaskStepsSection";
import { TaskAttachmentsSection } from "./TaskAttachmentsSection";
import { TaskOperationLogs } from "./TaskOperationLogs";

interface TaskDetailPanelProps {
  tasks: TaskItem[];
  detail: TaskDetail | null;
  loading: boolean;
  onSelectTask: (id: string) => void;
  onAddSubtask: (parent: TaskItem) => void;
  onEditTask: (task: TaskItem) => void;
  onDeleteTask: (task: TaskItem) => void;
  onStatusChange: (status: TaskStatus) => void;
  onDateChange: (date: string | null) => void;
  onDetailChanged: () => void;
}

export function TaskDetailPanel({
  tasks,
  detail,
  loading,
  onSelectTask,
  onAddSubtask,
  onEditTask,
  onDeleteTask,
  onStatusChange,
  onDateChange,
  onDetailChanged,
}: TaskDetailPanelProps) {
  const { t } = useTranslation();

  if (loading && !detail) {
    return (
      <div className="flex h-full items-center justify-center rounded-card border border-white/10 bg-white/[0.02] text-caption text-slate-500">
        {t("taskPlan.loading")}
      </div>
    );
  }

  if (!detail) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 rounded-card border border-white/10 bg-white/[0.02] text-slate-500">
        <ListChecks className="h-8 w-8 text-slate-600" />
        <span className="text-caption">{t("taskPlan.selectHint")}</span>
      </div>
    );
  }

  const { task } = detail;
  const ancestors = ancestorChain(tasks, task.id);
  const meta = STATUS_META[task.status] ?? STATUS_META.not_started;

  return (
    <div className="flex h-full min-h-0 flex-col rounded-card border border-white/10 bg-white/[0.02]">
      <div className="shrink-0 border-b border-white/10 px-5 py-4">
        {/* 祖先面包屑：一眼看清父子位置 */}
        <div className="mb-2 flex flex-wrap items-center gap-1 text-micro text-slate-400">
          {ancestors.length === 0 ? (
            <span className="text-slate-500">{t("taskPlan.topLevel")}</span>
          ) : (
            ancestors.map((a) => (
              <span data-ctx-row key={a.id} className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => onSelectTask(a.id)}
                  className="max-w-[200px] truncate rounded px-1 py-0.5 text-slate-300 hover:bg-white/10 hover:text-white"
                  title={a.title}
                >
                  {a.title}
                </button>
                <ChevronRight className="h-3 w-3 text-slate-600" />
              </span>
            ))
          )}
        </div>

        <div className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="break-words text-lg font-semibold leading-snug text-slate-100">{task.title}</h2>
            <div className="mt-2 flex flex-wrap items-center gap-2 text-micro text-slate-500">
              <span className={`rounded px-2 py-0.5 text-tiny font-medium ${meta.badgeClass}`}>{t(meta.key)}</span>
              <span>{t("taskPlan.metaCreated", { time: formatDateTime(task.createdAt) })}</span>
              <span>·</span>
              <span>{t("taskPlan.metaUpdated", { time: formatDateTime(task.updatedAt) })}</span>
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button type="button" onClick={() => onAddSubtask(task)} className="ui-btn flex h-8 items-center gap-1 px-2.5 text-tiny">
              <Plus className="h-3.5 w-3.5" />
              {t("taskPlan.addSubtask")}
            </button>
            <button type="button" onClick={() => onEditTask(task)} className="ui-btn flex h-8 items-center gap-1 px-2.5 text-tiny">
              <Pencil className="h-3.5 w-3.5" />
              {t("taskPlan.edit")}
            </button>
            <button
              type="button"
              onClick={() => onDeleteTask(task)}
              className="ui-btn flex h-8 items-center gap-1 px-2.5 text-tiny !text-rose-300 hover:!bg-rose-500/10"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {t("taskPlan.delete")}
            </button>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center gap-4">
          <div className="flex items-center gap-2">
            <span className="text-caption text-slate-400">{t("taskPlan.statusLabel")}</span>
            <div className="flex rounded-ctl border border-white/10 bg-white/[0.03] p-0.5">
              {STATUS_ORDER.map((status) => {
                const active = task.status === status;
                return (
                  <button
                    key={status}
                    type="button"
                    aria-pressed={active}
                    onClick={() => onStatusChange(status)}
                    className={`flex items-center gap-1.5 rounded-ctl px-3 py-1 text-caption transition-colors ${
                      active ? "bg-[var(--module-accent)] text-white" : "text-slate-300 hover:bg-white/5"
                    }`}
                  >
                    <span className={`h-1.5 w-1.5 rounded-full ${active ? "bg-white" : STATUS_META[status].dotClass}`} />
                    {t(STATUS_META[status].key)}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="flex items-center gap-2">
            <span className="flex items-center gap-1 text-caption text-slate-400">
              <Calendar className="h-3.5 w-3.5" />
              {t("taskPlan.dateLabel")}
            </span>
            <input
              type="date"
              value={task.scheduledDate ?? ""}
              onChange={(e) => onDateChange(e.target.value || null)}
              className="ui-input h-8 px-2 text-caption"
            />
            {task.scheduledDate && (
              <button
                type="button"
                onClick={() => onDateChange(todayStr())}
                className="text-micro text-slate-400 hover:text-slate-200"
                title={t("taskPlan.today")}
              >
                {t("taskPlan.today")}
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
        <TaskNotesSection key={`notes-${task.id}`} taskId={task.id} notes={detail.notes} onChanged={onDetailChanged} />
        <TaskStepsSection
          key={`steps-${task.id}`}
          taskId={task.id}
          taskTitle={task.title}
          steps={detail.steps}
          legacyContacts={detail.contacts}
          onChanged={onDetailChanged}
        />
        <TaskAttachmentsSection key={`att-${task.id}`} taskId={task.id} attachments={detail.attachments} onChanged={onDetailChanged} />
        <TaskOperationLogs logs={detail.logs} />
      </div>
    </div>
  );
}
