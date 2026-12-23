import { useState } from "react";
import { useTranslation } from "react-i18next";
import { inputCls, labelCls, SharedButton } from "../shared/Button";
import { SharedModal } from "../shared/Modal";
import { candidateParentOptions } from "./taskTree";
import { STATUS_META, STATUS_ORDER, type TaskItem, type TaskStatus } from "./types";

export interface TaskEditorSaveValues {
  title: string;
  parentId: string | null;
  scheduledDate: string | null;
  status: TaskStatus;
}

interface TaskEditorModalProps {
  task: TaskItem | null;
  initialParentId?: string | null;
  tasks: TaskItem[];
  onClose: () => void;
  onSave: (values: TaskEditorSaveValues) => Promise<void>;
}

export function TaskEditorModal({
  task,
  initialParentId = null,
  tasks,
  onClose,
  onSave,
}: TaskEditorModalProps) {
  const { t } = useTranslation();
  const [title, setTitle] = useState(task?.title ?? "");
  const [parentId, setParentId] = useState<string>(task?.parentId ?? initialParentId ?? "");
  const [date, setDate] = useState<string>(task?.scheduledDate ?? "");
  const [status, setStatus] = useState<TaskStatus>(task?.status ?? "not_started");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  const options = candidateParentOptions(tasks, task?.id ?? null);

  const save = async () => {
    const trimmed = title.trim();
    if (!trimmed) {
      setErr(t("taskPlan.titleRequired"));
      return;
    }
    if (busy) return;
    setBusy(true);
    setErr("");
    try {
      await onSave({
        title: trimmed,
        parentId: parentId || null,
        scheduledDate: date || null,
        status,
      });
    } catch (e) {
      setErr(String(e));
      setBusy(false);
    }
  };

  return (
    <SharedModal
      open
      onClose={onClose}
      closeDisabled={busy}
      width={480}
      title={task ? t("taskPlan.editTask") : t("taskPlan.newTask")}
      footer={
        <div className="ml-auto flex items-center gap-2">
          <SharedButton variant="secondary" onClick={onClose} disabled={busy}>
            {t("taskPlan.cancel")}
          </SharedButton>
          <SharedButton variant="primary" disabled={busy} onClick={() => void save()}>
            {t("taskPlan.save")}
          </SharedButton>
        </div>
      }
    >
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div>
          <label className={labelCls}>{t("taskPlan.titleLabel")}</label>
          <input
            autoFocus
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder={t("taskPlan.titlePlaceholder")}
            className={inputCls}
            maxLength={200}
          />
        </div>

        <div>
          <label className={labelCls}>{t("taskPlan.parentLabel")}</label>
          <select value={parentId} onChange={(e) => setParentId(e.target.value)} className={inputCls}>
            <option value="">{t("taskPlan.noParent")}</option>
            {options.map(({ task: opt, depth }) => (
              <option key={opt.id} value={opt.id}>
                {"　".repeat(Math.min(depth, 6))}{depth > 0 ? "└ " : ""}{opt.title}
              </option>
            ))}
          </select>
          <p className="mt-1 text-micro text-slate-500">{t("taskPlan.parentHint")}</p>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className={labelCls}>{t("taskPlan.statusLabel")}</label>
            <select value={status} onChange={(e) => setStatus(e.target.value as TaskStatus)} className={inputCls}>
              {STATUS_ORDER.map((s) => (
                <option key={s} value={s}>{t(STATUS_META[s].key)}</option>
              ))}
            </select>
          </div>
          <div>
            <label className={labelCls}>{t("taskPlan.dateLabel")}</label>
            <input type="date" value={date} onChange={(e) => setDate(e.target.value)} className={inputCls} />
          </div>
        </div>

        {err && <div className="rounded-ctl bg-rose-500/10 px-3 py-2 text-tiny text-rose-300">{err}</div>}
      </form>
    </SharedModal>
  );
}
