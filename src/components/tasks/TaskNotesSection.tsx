import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { BookOpen, KeyRound, Plus, Trophy } from "lucide-react";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { tasksApi, todayStr, type TaskNote } from "./types";
import { diaryStats, filterAndSortNotes, type DiaryFilter } from "./taskDiary";
import { TaskNoteCard } from "./TaskNoteCard";

interface TaskNotesSectionProps {
  taskId: string;
  notes: TaskNote[];
  onChanged: () => void;
}

export function TaskNotesSection({ taskId, notes, onChanged }: TaskNotesSectionProps) {
  const { t } = useTranslation();
  const [content, setContent] = useState("");
  const [noteDate, setNoteDate] = useState(todayStr);
  const [isMilestone, setIsMilestone] = useState(false);
  const [isKeyPoint, setIsKeyPoint] = useState(false);
  const [filter, setFilter] = useState<DiaryFilter>("all");
  const [busy, setBusy] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<TaskNote | null>(null);

  const stats = useMemo(() => diaryStats(notes), [notes]);
  const visible = useMemo(() => filterAndSortNotes(notes, filter), [notes, filter]);

  const run = async (fn: () => Promise<unknown>, context: string, after?: () => void) => {
    if (busy) return;
    setBusy(true);
    try {
      await fn();
      after?.();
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
    if (!value || busy) return;
    void run(
      () => tasksApi.addNote(taskId, value, noteDate || todayStr(), isMilestone, isKeyPoint),
      "tasks.addNote",
      () => {
        setContent("");
        setIsMilestone(false);
        setIsKeyPoint(false);
      },
    );
  };

  const saveEdit = (note: TaskNote, text: string, date: string, m: boolean, k: boolean) => {
    void run(
      () => tasksApi.updateNote(note.id, text, date, m, k),
      "tasks.updateNote",
      () => setEditingId(null),
    );
  };

  const toggleTag = (note: TaskNote, tag: "milestone" | "keyPoint") => {
    const nextM = tag === "milestone" ? !note.isMilestone : note.isMilestone;
    const nextK = tag === "keyPoint" ? !note.isKeyPoint : note.isKeyPoint;
    void run(
      () => tasksApi.updateNote(note.id, note.content, note.noteDate, nextM, nextK),
      "tasks.toggleTag",
    );
  };

  const filters: Array<{ value: DiaryFilter; label: string; count: number; activeCls: string }> = [
    {
      value: "all",
      label: t("taskPlan.filterAll"),
      count: stats.total,
      activeCls: "bg-[var(--module-accent)] text-white",
    },
    {
      value: "milestone",
      label: t("taskPlan.milestone"),
      count: stats.milestone,
      activeCls: "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/30",
    },
    {
      value: "keyPoint",
      label: t("taskPlan.keyPoint"),
      count: stats.keyPoint,
      activeCls: "bg-violet-500/20 text-violet-200 ring-1 ring-violet-400/30",
    },
  ];

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.02] p-4">
      <div className="mb-3.5 flex flex-wrap items-center gap-2.5">
        <span className="flex h-7 w-7 items-center justify-center rounded-ctl bg-[var(--module-accent-soft)] text-[var(--module-accent)]">
          <BookOpen className="h-4 w-4" />
        </span>
        <h3 className="text-body font-semibold text-slate-100">{t("taskPlan.notesTitle")}</h3>
        <span className="rounded-full bg-white/10 px-2 py-0.5 text-micro tabular-nums text-slate-300">
          {stats.total}
        </span>

        <div className="ml-auto flex flex-wrap items-center gap-1 rounded-ctl border border-white/10 bg-white/[0.03] p-0.5">
          {filters.map((f) => (
            <button
              key={f.value}
              type="button"
              aria-pressed={filter === f.value}
              onClick={() => setFilter(f.value)}
              className={`flex items-center gap-1 rounded-ctl px-2 py-1 text-micro transition-colors ${
                filter === f.value ? f.activeCls : "text-slate-400 hover:bg-white/5 hover:text-slate-200"
              }`}
            >
              {f.value === "milestone" && <Trophy className="h-3 w-3" />}
              {f.value === "keyPoint" && <KeyRound className="h-3 w-3" />}
              <span>{f.label}</span>
              <span className="tabular-nums opacity-80">{f.count}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="rounded-card border border-[var(--module-accent)]/20 bg-gradient-to-br from-[var(--module-accent)]/[0.07] via-white/[0.02] to-violet-500/[0.04] p-3">
        <div className="mb-2 flex flex-wrap items-center gap-2">
          <input
            type="date"
            aria-label={t("taskPlan.noteDateLabel")}
            value={noteDate}
            onChange={(e) => setNoteDate(e.target.value)}
            className="ui-input h-7 px-2 text-tiny"
          />
          <button
            type="button"
            aria-pressed={isMilestone}
            onClick={() => setIsMilestone((v) => !v)}
            className={`flex items-center gap-1 rounded-full px-2.5 py-1 text-micro transition-colors ${
              isMilestone
                ? "bg-amber-500/20 font-medium text-amber-200 ring-1 ring-amber-400/30"
                : "bg-white/[0.03] text-slate-400 hover:text-amber-200"
            }`}
          >
            <Trophy className="h-3 w-3" />
            {t("taskPlan.milestone")}
          </button>
          <button
            type="button"
            aria-pressed={isKeyPoint}
            onClick={() => setIsKeyPoint((v) => !v)}
            className={`flex items-center gap-1 rounded-full px-2.5 py-1 text-micro transition-colors ${
              isKeyPoint
                ? "bg-violet-500/20 font-medium text-violet-200 ring-1 ring-violet-400/30"
                : "bg-white/[0.03] text-slate-400 hover:text-violet-200"
            }`}
          >
            <KeyRound className="h-3 w-3" />
            {t("taskPlan.keyPoint")}
          </button>
        </div>
        <textarea
          rows={3}
          value={content}
          onChange={(e) => setContent(e.target.value)}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !e.nativeEvent.isComposing) {
              e.preventDefault();
              add();
            }
          }}
          placeholder={t("taskPlan.notePlaceholder")}
          className="ui-input w-full resize-y px-3 py-2 text-caption leading-relaxed"
        />
        <div className="mt-2 flex items-center justify-between gap-2">
          <span className="text-micro text-slate-500">Ctrl + Enter</span>
          <button
            type="button"
            disabled={busy || !content.trim()}
            onClick={add}
            className="ui-btn ui-btn-primary flex h-8 items-center gap-1.5 px-3.5 text-caption shadow-sm disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" />
            {t("taskPlan.addNote")}
          </button>
        </div>
      </div>

      <div className="mt-4">
        {visible.length === 0 ? (
          <div className="rounded-card border border-dashed border-white/10 py-6 text-center text-tiny text-slate-500">
            {notes.length === 0 ? t("taskPlan.noteEmpty") : t("taskPlan.diaryFilterEmpty")}
          </div>
        ) : (
          visible.map((note, idx) => (
            <TaskNoteCard
              key={note.id}
              note={note}
              busy={busy}
              editing={editingId === note.id}
              isLast={idx === visible.length - 1}
              onStartEdit={() => setEditingId(note.id)}
              onCancelEdit={() => setEditingId(null)}
              onSave={(text, date, m, k) => saveEdit(note, text, date, m, k)}
              onToggleTag={(tag) => toggleTag(note, tag)}
              onDelete={() => setDeleting(note)}
            />
          ))
        )}
      </div>

      <ConfirmDialog
        open={!!deleting}
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          const target = deleting;
          setDeleting(null);
          if (target) {
            void run(() => tasksApi.deleteNote(target.id), "tasks.deleteNote");
          }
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
