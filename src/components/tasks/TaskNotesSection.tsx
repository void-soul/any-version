import { useState } from "react";
import { useTranslation } from "react-i18next";
import { BookOpen, Check, Pencil, Plus, Trash2, X } from "lucide-react";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { formatDateTime, tasksApi, todayStr, type TaskNote } from "./types";

interface TaskNotesSectionProps {
  taskId: string;
  notes: TaskNote[];
  onChanged: () => void;
}

export function TaskNotesSection({ taskId, notes, onChanged }: TaskNotesSectionProps) {
  const { t } = useTranslation();
  const [content, setContent] = useState("");
  const [noteDate, setNoteDate] = useState(todayStr);
  const [busy, setBusy] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingText, setEditingText] = useState("");
  const [deleting, setDeleting] = useState<TaskNote | null>(null);

  const run = async (fn: () => Promise<unknown>, context: string) => {
    if (busy) return;
    setBusy(true);
    try {
      await fn();
      onChanged();
    } catch (err) {
      reportInvokeError(err, {
        context,
        notify: true,
        message: t("taskPlan.operationFailed", { err: String(err).replace(/^Error:\s*/, "") }),
      });
    } finally {
      setBusy(false);
    }
  };

  const add = () => {
    const value = content.trim();
    if (!value) return;
    run(
      async () => {
        await tasksApi.addNote(taskId, value, noteDate || todayStr());
        setContent("");
      },
      "tasks.addNote",
    );
  };

  const saveEdit = (note: TaskNote) => {
    const value = editingText.trim();
    if (!value) return;
    run(
      async () => {
        await tasksApi.updateNote(note.id, value);
        setEditingId(null);
      },
      "tasks.updateNote",
    );
  };

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.02] p-3.5">
      <div className="mb-3 flex items-center gap-2">
        <BookOpen className="h-4 w-4 text-[var(--module-accent)]" />
        <h3 className="text-body font-semibold text-slate-100">{t("taskPlan.notesTitle")}</h3>
        <span className="rounded bg-white/10 px-1.5 text-micro text-slate-300">{notes.length}</span>
      </div>

      <div className="rounded-ctl border border-white/10 bg-white/[0.03] p-2.5">
        <div className="mb-2 flex items-center gap-2">
          <span className="text-micro text-slate-400">{t("taskPlan.noteDateLabel")}</span>
          <input
            type="date"
            value={noteDate}
            onChange={(e) => setNoteDate(e.target.value)}
            className="ui-input h-7 px-2 text-tiny"
          />
        </div>
        <textarea
          rows={2}
          value={content}
          onChange={(e) => setContent(e.target.value)}
          placeholder={t("taskPlan.notePlaceholder")}
          className="ui-input w-full resize-y px-2.5 py-2 text-caption"
        />
        <div className="mt-2 flex justify-end">
          <button
            type="button"
            disabled={busy || !content.trim()}
            onClick={add}
            className="ui-btn ui-btn-primary flex h-7 items-center gap-1 px-3 text-tiny disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" />
            {t("taskPlan.addNote")}
          </button>
        </div>
      </div>

      <div className="mt-3 space-y-2">
        {notes.length === 0 ? (
          <div className="py-4 text-center text-tiny text-slate-500">{t("taskPlan.noteEmpty")}</div>
        ) : (
          notes.map((note) => (
            <div data-ctx-row key={note.id} className="rounded-ctl border border-white/5 bg-white/[0.02] px-3 py-2">
              <div className="flex items-center gap-2 text-micro text-slate-400">
                <span className="rounded bg-sky-500/15 px-1.5 py-0.5 font-medium text-sky-300">{note.noteDate}</span>
                <span>{formatDateTime(note.createdAt)}</span>
                <div className="ml-auto flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      setEditingId(note.id);
                      setEditingText(note.content);
                    }}
                    title={t("taskPlan.editNote")}
                    className="rounded p-1 text-slate-400 hover:bg-white/10 hover:text-slate-200"
                  >
                    <Pencil className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setDeleting(note)}
                    title={t("taskPlan.deleteNote")}
                    className="rounded p-1 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
              {editingId === note.id ? (
                <div className="mt-2">
                  <textarea
                    rows={3}
                    value={editingText}
                    onChange={(e) => setEditingText(e.target.value)}
                    className="ui-input w-full px-2.5 py-1.5 text-caption"
                  />
                  <div className="mt-1.5 flex justify-end gap-1.5">
                    <button type="button" onClick={() => setEditingId(null)} className="ui-btn flex h-6 items-center gap-1 px-2 text-micro">
                      <X className="h-3 w-3" /> {t("taskPlan.cancel")}
                    </button>
                    <button
                      type="button"
                      disabled={busy || !editingText.trim()}
                      onClick={() => saveEdit(note)}
                      className="ui-btn ui-btn-primary flex h-6 items-center gap-1 px-2 text-micro"
                    >
                      <Check className="h-3 w-3" /> {t("taskPlan.save")}
                    </button>
                  </div>
                </div>
              ) : (
                <p className="mt-1.5 whitespace-pre-wrap break-words text-caption leading-relaxed text-slate-200">{note.content}</p>
              )}
            </div>
          ))
        )}
      </div>

      <ConfirmDialog
        open={!!deleting}
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          const target = deleting;
          setDeleting(null);
          if (target) run(() => tasksApi.deleteNote(target.id), "tasks.deleteNote");
        }}
        title={t("taskPlan.deleteNote")}
        desc={deleting ? deleting.content.slice(0, 120) : ""}
        confirmText={t("taskPlan.delete")}
        cancelText={t("taskPlan.cancel")}
        danger
      />
    </section>
  );
}
