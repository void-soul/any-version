// 任务编辑弹窗（新建与编辑共用）。从 TaskCalendarPanel 抽出：它完全自包含，
// 面板只负责开关与保存后刷新。
//
// 打开**已有任务**先只读浏览，点「编辑」才进可编辑态；新建任务直接就是编辑态。
// 为什么：点开一个任务就想改内容，是最容易误改的路径（顺手把字删了、进度拖错了）。
// 默认浏览把「看」和「改」分开，改动变得有明确意图。

import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle, Clock, Pencil, Trash2,
} from "lucide-react";
import { SharedButton, inputCls, labelCls } from "../shared/Button";
import { SharedModal } from "../shared/Modal";
import { MarkdownFieldEditor } from "../shared/markdown/MarkdownFieldEditor";
import { isOverdue } from "./calendarRange";
import { TaskLogsSection } from "./TaskLogsSection";
import {
  PRIORITY_META, STATUS_META, STATUS_ORDER, addDays, formatMinutes, progressColor,
  progressForStatus, statusFromProgress, tasksApi, todayStr,
  type TaskItem, type TaskPriority, type TaskStatus,
} from "./types";

const PRIORITY_ORDER: TaskPriority[] = ["low", "medium", "high", "urgent"];
const PRIORITY_LABEL: Record<TaskPriority, string> = {
  low: "taskPlan.priorityLow",
  medium: "taskPlan.priorityMedium",
  high: "taskPlan.priorityHigh",
  urgent: "taskPlan.priorityUrgent",
};

export function TaskEditorModal({
  task, day, onClose, onSaved, onRequestDelete, initialParentId = null, parentOptions = [],
}: {
  task: TaskItem | null;
  day: string;
  onClose: () => void;
  onSaved: () => void;
  onRequestDelete: (task: TaskItem) => void;
  /** 新建子任务时预置父任务 */
  initialParentId?: string | null;
  /** 可选的父任务列表（排除自己及后代） */
  parentOptions?: TaskItem[];
}) {
  const { t } = useTranslation();
  const today = todayStr();
  const [title, setTitle] = useState(task?.title ?? "");
  const [date, setDate] = useState(task?.scheduledDate ?? day);
  const [priority, setPriority] = useState<TaskPriority>((task?.priority as TaskPriority) ?? "medium");
  const [progress, setProgress] = useState(task?.progress ?? 0);
  const [status, setStatus] = useState<TaskStatus>(task?.status ?? statusFromProgress(task?.progress ?? 0));
  const [parentId, setParentId] = useState<string | null>(task?.parentId ?? initialParentId);
  const [tags, setTags] = useState(task?.tags ?? "");
  const [description, setDescription] = useState(task?.description ?? "");
  const [detail, setDetail] = useState(task?.detail ?? "");
  const [estimate, setEstimate] = useState(task?.estimateMinutes ?? 0);
  const busyRef = useRef(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [editing, setEditing] = useState(!task);
  /** 只读浏览态 */
  const ro = !!task && !editing;

  // 自己与自己的后代不能当父任务，避免形成环（后端也会再校验一次）
  const forbiddenParents = new Set<string>();
  if (task) {
    forbiddenParents.add(task.id);
    let changed = true;
    while (changed) {
      changed = false;
      for (const candidate of parentOptions) {
        if (
          candidate.parentId &&
          (candidate.parentId === task.id || forbiddenParents.has(candidate.parentId)) &&
          !forbiddenParents.has(candidate.id)
        ) {
          forbiddenParents.add(candidate.id);
          changed = true;
        }
      }
    }
  }

  const late = !!task && isOverdue({ progress, scheduledDate: date || null }, today);

  /** 选一个本地文件插入详细说明（绝对路径：任务不属于任何项目目录，
   *  相对路径没有可解析的根，所以一律存绝对路径）。 */
  const pickTaskFile = async () => {
    const sel = await open({ multiple: false, title: t("taskPlan.pickFileTitle") });
    if (!sel) return null;
    return typeof sel === "string" ? sel : null;
  };

  const save = async () => {
    if (busyRef.current) return;
    const trimmed = title.trim();
    if (!trimmed) {
      setErr(t("taskPlan.titleRequired"));
      return;
    }
    busyRef.current = true;
    setBusy(true);
    setErr("");
    try {
      if (task) {
        await tasksApi.update(task.id, {
          title: trimmed,
          scheduledDate: date || null,
          parentId,
          priority,
          status,
          progress,
          tags,
          description,
          detail,
          estimateMinutes: estimate,
        });
        // 活动任务的进度变化走专用命令，留一条 move record
        if (status !== "deleted" && status !== "abandoned" && progress !== task.progress) {
          await tasksApi.setProgress(task.id, { progress });
        }
      } else {
        await tasksApi.create({
          title: trimmed,
          scheduledDate: date || null,
          parentId,
          priority,
          status,
          progress,
          tags,
          description,
          detail,
          estimateMinutes: estimate,
        });
      }
      onSaved();
    } catch (e) {
      setErr(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  const carryToToday = async () => {
    if (!task || busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setErr("");
    try {
      await tasksApi.move(task.id, { toDate: today, reason: t("taskPlan.carryReason") });
      onSaved();
    } catch (e) {
      setErr(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  return (
    <SharedModal
      open
      onClose={onClose}
      closeDisabled={busy}
      width={520}
      title={task ? (ro ? t("taskPlan.viewTask") : t("taskPlan.editTask")) : t("taskPlan.newTask")}
      footer={
        <>
          {/* 彻底删除只在编辑态露出；普通删除/废弃通过状态字段完成 */}
          {task && !ro && (
            <SharedButton variant="ghost" className="!text-rose-300 hover:!bg-rose-500/10" disabled={busy}
              onClick={() => onRequestDelete(task)}>
              <Trash2 className="h-3 w-3" />
              {t("taskPlan.purge")}
            </SharedButton>
          )}
          <div className="ml-auto flex items-center gap-2">
            {ro ? (
              <>
                <SharedButton variant="secondary" onClick={onClose} disabled={busy}>{t("taskPlan.close")}</SharedButton>
                <SharedButton variant="primary" disabled={busy} onClick={() => setEditing(true)}>
                  <Pencil className="h-3 w-3" />
                  {t("taskPlan.edit")}
                </SharedButton>
              </>
            ) : (
              <>
                <SharedButton variant="secondary" onClick={onClose} disabled={busy}>{t("taskPlan.cancel")}</SharedButton>
                <SharedButton variant="primary" disabled={busy} onClick={() => void save()}>{t("taskPlan.save")}</SharedButton>
              </>
            )}
          </div>
        </>
      }
    >
      {err && (
        <div className="flex items-start gap-2 rounded-ctl border border-rose-500/25 bg-rose-500/10 px-3 py-2 text-caption text-rose-300">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="min-w-0 flex-1 break-all">{err}</span>
        </div>
      )}

      <fieldset disabled={busy} className="min-w-0 space-y-3">
      <div>
        <label className={labelCls}>{t("taskPlan.titleLabel")}</label>
        {ro ? (
          <div className="text-body font-semibold text-slate-100 break-words">{title || "—"}</div>
        ) : (
          <input className={inputCls} autoFocus value={title}
            placeholder={t("taskPlan.titlePlaceholder")}
            onChange={(e) => setTitle(e.target.value)} />
        )}
      </div>

      <div className="grid grid-cols-2 gap-3">
        <div>
          <label className={labelCls}>{t("taskPlan.dueLabel")}</label>
          {ro ? (
            <div className="text-caption text-slate-300">{date || t("taskPlan.unscheduled")}</div>
          ) : (
            <>
              <input type="date" className={inputCls} value={date} onChange={(e) => setDate(e.target.value)} />
              <div className="mt-1 flex items-center gap-1">
                <button type="button" onClick={() => setDate(todayStr())}
                  className="rounded border border-white/10 px-1.5 py-0.5 text-tiny text-slate-400 hover:bg-white/10">
                  {t("taskPlan.setToday")}
                </button>
                <button type="button" onClick={() => setDate(addDays(todayStr(), 1))}
                  className="rounded border border-white/10 px-1.5 py-0.5 text-tiny text-slate-400 hover:bg-white/10">
                  {t("taskPlan.setTomorrow")}
                </button>
                <button type="button" onClick={() => setDate("")}
                  className="rounded border border-white/10 px-1.5 py-0.5 text-tiny text-slate-400 hover:bg-white/10">
                  {t("taskPlan.unschedule")}
                </button>
              </div>
              {!date && <div className="mt-1 text-tiny text-slate-500">{t("taskPlan.unscheduledHint")}</div>}
            </>
          )}
        </div>
        <div>
          <label className={labelCls}>{t("taskPlan.priorityLabel")}</label>
          {ro ? (
            <span className={`inline-flex items-center rounded-ctl border px-2 py-1 text-tiny font-semibold ${PRIORITY_META[priority].bg} ${PRIORITY_META[priority].text}`}>
              {t(PRIORITY_LABEL[priority])}
            </span>
          ) : (
            <div className="flex items-center gap-1">
              {PRIORITY_ORDER.map((p) => (
                <button key={p} type="button" onClick={() => setPriority(p)}
                  className={`flex-1 rounded-ctl border px-1.5 py-1 text-tiny transition ${
                    priority === p ? `${PRIORITY_META[p].bg} ${PRIORITY_META[p].text} font-semibold` : "border-white/10 text-slate-400 hover:bg-white/5"
                  }`}>
                  {t(PRIORITY_LABEL[p])}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      <div className="grid grid-cols-2 gap-3">
        <div>
          <label className={labelCls}>{t("taskPlan.statusLabel")}</label>
          {ro ? (
            <div className="text-caption text-slate-300">{t(STATUS_META[status].key)}</div>
          ) : (
            <select
              className={inputCls}
              value={status}
              onChange={(e) => {
                const next = e.target.value as TaskStatus;
                setStatus(next);
                setProgress(progressForStatus(next, progress));
              }}
            >
              {STATUS_ORDER.map((s) => (
                <option key={s} value={s}>{t(STATUS_META[s].key)}</option>
              ))}
            </select>
          )}
        </div>
        <div>
          <label className={labelCls}>{t("taskPlan.parentTask")}</label>
          {ro ? (
            <div className="text-caption text-slate-300">
              {parentOptions.find((p) => p.id === parentId)?.title || t("taskPlan.noParent")}
            </div>
          ) : (
            <select className={inputCls} value={parentId ?? ""}
              onChange={(e) => setParentId(e.target.value || null)}>
              <option value="">{t("taskPlan.noParent")}</option>
              {parentOptions
                .filter((p) => !forbiddenParents.has(p.id))
                .map((p) => <option key={p.id} value={p.id}>{p.title || t("taskPlan.untitled")}</option>)}
            </select>
          )}
        </div>
      </div>

      <div>
        <label className={labelCls}>{t("taskPlan.estimateLabel")}</label>
        {ro ? (
          <div className="text-caption text-slate-300">{estimate > 0 ? formatMinutes(estimate) : "—"}</div>
        ) : (
          <div className="flex items-center gap-2">
            <input
              type="number"
              min={0}
              step={15}
              className={`${inputCls} !w-28`}
              value={estimate || ""}
              placeholder="0"
              onChange={(e) => setEstimate(Math.max(0, Number(e.target.value) || 0))}
            />
            {estimate > 0 && <span className="text-tiny text-slate-500">= {formatMinutes(estimate)}</span>}
          </div>
        )}
      </div>

      <div>
        <label className={labelCls}>
          {t("taskPlan.progressLabel")} · {progress}%
          <span className="ml-2 font-normal text-slate-500">{t(STATUS_META[status].key)}</span>
        </label>
        {!ro && (
          <div className="flex items-center gap-2">
            <input type="range" min={0} max={100} step={5} value={progress}
              onChange={(e) => {
                const value = Number(e.target.value);
                setProgress(value);
                setStatus(statusFromProgress(value));
              }}
              className="h-1.5 flex-1 cursor-pointer accent-[var(--module-accent)]" />
            <div className="flex items-center gap-1">
              {[0, 50, 100].map((p) => (
                <button key={p} type="button" onClick={() => {
                  setProgress(p);
                  setStatus(statusFromProgress(p));
                }}
                  className={`rounded border px-1.5 py-0.5 text-tiny transition ${
                    progress === p ? "border-white/25 bg-white/10 text-white" : "border-white/10 text-slate-400 hover:bg-white/5"
                  }`}>
                  {p}%
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-white/10">
          <div className={`h-full ${progressColor(progress)}`} style={{ width: `${progress}%` }} />
        </div>
      </div>

      <div>
        <label className={labelCls}>{t("taskPlan.tagsLabel")}</label>
        {ro ? (
          <div className="text-caption text-slate-300 break-words">{tags || "—"}</div>
        ) : (
          <input className={inputCls} value={tags} placeholder={t("taskPlan.tagsPlaceholder")}
            onChange={(e) => setTags(e.target.value)} />
        )}
      </div>

      <div>
        <label className={labelCls}>{t("taskPlan.descriptionLabel")}</label>
        {ro ? (
          <div className="whitespace-pre-wrap break-words text-caption leading-relaxed text-slate-300">
            {description || "—"}
          </div>
        ) : (
          <textarea className={`${inputCls} !h-16 resize-none py-1.5`} value={description}
            onChange={(e) => setDescription(e.target.value)} />
        )}
      </div>

      {/* 详细说明：Markdown + 本地文件链接。链接点在预览里即可打开，
          与思维导图里的文件链接是同一套做法（复用 MindmapMarkdown 渲染）。 */}
      <div className="flex min-h-0 flex-col">
        <label className={labelCls}>{t("taskPlan.detailLabel")}</label>
        <MarkdownFieldEditor
          value={detail}
          onChange={setDetail}
          minHeight="140px"
          pickFile={pickTaskFile}
          readOnly={ro}
        />
      </div>

      {/* 复盘记录：记日志不算改任务，浏览态同样可记 */}
      {task && <TaskLogsSection taskId={task.id} />}

      {task && (
        <div className="flex flex-wrap items-center gap-2 border-t border-white/10 pt-2 text-tiny text-slate-500">
          <Clock className="h-3 w-3" />
          {t("taskPlan.metaLine", {
            created: task.createdAt.slice(0, 10),
            updated: task.updatedAt.slice(0, 10),
          })}
          {!ro && late && (
            <button type="button" disabled={busy} onClick={() => void carryToToday()}
              className="ml-auto rounded-md border border-[var(--module-accent-ring)] bg-[var(--module-accent-soft)] px-2 py-0.5 text-tiny text-[var(--module-accent)] transition hover:bg-[var(--module-accent-ring)] disabled:opacity-50">
              {t("taskPlan.carryToToday")}
            </button>
          )}
        </div>
      )}
      </fieldset>
    </SharedModal>
  );
}
