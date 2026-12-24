import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import { ExternalLink, FileText, FolderOpen, Paperclip, Plus, Trash2 } from "lucide-react";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { formatDateTime, formatFileSize, tasksApi, type TaskAttachment } from "./types";

interface TaskAttachmentsSectionProps {
  taskId: string;
  attachments: TaskAttachment[];
  onChanged: () => void;
}

export function TaskAttachmentsSection({ taskId, attachments, onChanged }: TaskAttachmentsSectionProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState<TaskAttachment | null>(null);

  const reportError = (context: string, err: unknown) =>
    reportInvokeError(err, {
      context,
      notify: true,
      message: t("taskPlan.operationFailed", { err: String(err).replace(/^Error:\s*/, "") }),
    });

  const pickAndAdd = async () => {
    if (busy) return;
    try {
      const selected = await open({ multiple: true, title: t("taskPlan.pickFilesTitle") });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      if (paths.length === 0) return;
      setBusy(true);
      await tasksApi.addAttachments(taskId, paths);
      onChanged();
    } catch (err) {
      reportError("tasks.addAttachments", err);
    } finally {
      setBusy(false);
    }
  };

  const openFile = async (att: TaskAttachment) => {
    try {
      await tasksApi.openAttachment(att.id);
    } catch (err) {
      reportError("tasks.openAttachment", err);
    }
  };

  const revealFile = async (att: TaskAttachment) => {
    try {
      await tasksApi.revealAttachment(att.id);
    } catch (err) {
      reportError("tasks.revealAttachment", err);
    }
  };

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.02] p-3.5">
      <div className="mb-3 flex items-center gap-2">
        <Paperclip className="h-4 w-4 text-[var(--module-accent)]" />
        <h3 className="text-body font-semibold text-slate-100">{t("taskPlan.attachmentsTitle")}</h3>
        <span className="rounded bg-white/10 px-1.5 text-micro text-slate-300">{attachments.length}</span>
        <button
          type="button"
          disabled={busy}
          onClick={() => void pickAndAdd()}
          className="ui-btn ml-auto flex h-7 items-center gap-1 px-2.5 text-tiny disabled:opacity-40"
        >
          <Plus className="h-3.5 w-3.5" />
          {t("taskPlan.addAttachments")}
        </button>
      </div>
      <p className="-mt-1.5 mb-3 text-micro text-slate-500">{t("taskPlan.attachmentManagedHint")}</p>

      {attachments.length === 0 ? (
        <div className="py-3 text-tiny text-slate-500">{t("taskPlan.attachmentEmpty")}</div>
      ) : (
        <div className="space-y-1.5">
          {attachments.map((att) => (
            <div data-ctx-row
              key={att.id}
              className="flex items-center gap-2.5 rounded-ctl border border-white/5 bg-white/[0.03] px-2.5 py-2"
            >
              <FileText className="h-4 w-4 shrink-0 text-sky-300/80" />
              <div className="min-w-0 flex-1">
                <div className="truncate text-caption text-slate-100" title={att.fileName}>
                  {att.fileName}
                </div>
                <div className="text-micro text-slate-500">
                  {formatFileSize(att.sizeBytes)} · {formatDateTime(att.createdAt)}
                </div>
              </div>
              <button
                type="button"
                onClick={() => void openFile(att)}
                title={t("taskPlan.openAttachment")}
                className="ui-btn flex h-7 items-center gap-1 px-2 text-tiny"
              >
                <ExternalLink className="h-3 w-3" />
                {t("taskPlan.openAttachment")}
              </button>
              <button
                type="button"
                onClick={() => void revealFile(att)}
                title={t("taskPlan.revealAttachment")}
                aria-label={t("taskPlan.revealAttachment")}
                className="rounded p-1.5 text-slate-400 hover:bg-sky-500/15 hover:text-sky-300"
              >
                <FolderOpen className="h-4 w-4" />
              </button>
              <button
                type="button"
                onClick={() => setDeleting(att)}
                title={t("taskPlan.removeAttachment")}
                aria-label={t("taskPlan.removeAttachment")}
                className="rounded p-1.5 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}

      <ConfirmDialog
        open={!!deleting}
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          const target = deleting;
          setDeleting(null);
          if (!target || busy) return;
          setBusy(true);
          tasksApi
            .removeAttachment(target.id)
            .then(onChanged)
            .catch((err) => reportError("tasks.removeAttachment", err))
            .finally(() => setBusy(false));
        }}
        title={t("taskPlan.removeAttachment")}
        desc={deleting ? `${deleting.fileName} — ${t("taskPlan.removeAttachmentHint")}` : ""}
        confirmText={t("taskPlan.delete")}
        cancelText={t("taskPlan.cancel")}
        danger
      />
    </section>
  );
}
