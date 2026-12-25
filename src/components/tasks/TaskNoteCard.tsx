import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, KeyRound, Pencil, Sparkles, Trash2, Trophy, X } from "lucide-react";
import { formatDateTime, type TaskNote } from "./types";
import {
  NOTE_CARD_TONE_CLASS,
  NOTE_NODE_TONE_CLASS,
  noteTone,
  weekdayOf,
} from "./taskDiary";

interface TaskNoteCardProps {
  note: TaskNote;
  busy: boolean;
  editing: boolean;
  isLast: boolean;
  onStartEdit: () => void;
  onCancelEdit: () => void;
  onSave: (content: string, noteDate: string, isMilestone: boolean, isKeyPoint: boolean) => void;
  onToggleTag: (tag: "milestone" | "keyPoint") => void;
  onDelete: () => void;
}

export function TaskNoteCard({
  note,
  busy,
  editing,
  isLast,
  onStartEdit,
  onCancelEdit,
  onSave,
  onToggleTag,
  onDelete,
}: TaskNoteCardProps) {
  const { t, i18n } = useTranslation();
  const [draftText, setDraftText] = useState(note.content);
  const [draftDate, setDraftDate] = useState(note.noteDate);
  const [draftMilestone, setDraftMilestone] = useState(note.isMilestone);
  const [draftKeyPoint, setDraftKeyPoint] = useState(note.isKeyPoint);

  useEffect(() => {
    if (editing) {
      setDraftText(note.content);
      setDraftDate(note.noteDate);
      setDraftMilestone(note.isMilestone);
      setDraftKeyPoint(note.isKeyPoint);
    }
  }, [editing, note]);

  const tone = noteTone(note);
  const mActive = editing ? draftMilestone : note.isMilestone;
  const kActive = editing ? draftKeyPoint : note.isKeyPoint;

  const milestoneChip = (
    <button
      type="button"
      disabled={busy}
      aria-pressed={mActive}
      onClick={() => (editing ? setDraftMilestone((v) => !v) : onToggleTag("milestone"))}
      className={`flex items-center gap-1 rounded-full px-2 py-0.5 text-micro transition-colors ${
        mActive
          ? "bg-amber-500/20 font-medium text-amber-200 ring-1 ring-amber-400/30"
          : "text-slate-500 hover:bg-amber-500/10 hover:text-amber-200/80"
      }`}
    >
      <Trophy className="h-3 w-3" />
      {t("taskPlan.milestone")}
    </button>
  );

  const keyPointChip = (
    <button
      type="button"
      disabled={busy}
      aria-pressed={kActive}
      onClick={() => (editing ? setDraftKeyPoint((v) => !v) : onToggleTag("keyPoint"))}
      className={`flex items-center gap-1 rounded-full px-2 py-0.5 text-micro transition-colors ${
        kActive
          ? "bg-violet-500/20 font-medium text-violet-200 ring-1 ring-violet-400/30"
          : "text-slate-500 hover:bg-violet-500/10 hover:text-violet-200/80"
      }`}
    >
      <KeyRound className="h-3 w-3" />
      {t("taskPlan.keyPoint")}
    </button>
  );

  const nodeIcon =
    note.isMilestone && note.isKeyPoint ? (
      <Sparkles className="h-3.5 w-3.5" />
    ) : note.isMilestone ? (
      <Trophy className="h-3.5 w-3.5" />
    ) : note.isKeyPoint ? (
      <KeyRound className="h-3.5 w-3.5" />
    ) : (
      <span className="h-1.5 w-1.5 rounded-full bg-current" />
    );

  return (
    <div data-ctx-row className="group flex gap-3">
      <div className="flex w-8 shrink-0 flex-col items-center">
        <span
          className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full border shadow-sm ${NOTE_NODE_TONE_CLASS[tone]}`}
        >
          {nodeIcon}
        </span>
        {!isLast && (
          <span className="mt-1 w-px flex-1 bg-gradient-to-b from-white/15 to-white/5" />
        )}
      </div>

      <div
        className={`mb-3 min-w-0 flex-1 rounded-card border px-3.5 py-3 transition-colors ${NOTE_CARD_TONE_CLASS[tone]} ${
          isLast ? "mb-0" : ""
        }`}
      >
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5 text-micro text-slate-400">
          <span className="rounded bg-sky-500/15 px-2 py-0.5 font-medium text-sky-300">{note.noteDate}</span>
          <span className="text-slate-400">{weekdayOf(note.noteDate, i18n.language)}</span>
          <span className="text-slate-600">{formatDateTime(note.createdAt)}</span>
          <div className="ml-auto flex items-center gap-0.5 opacity-75 transition-opacity group-hover:opacity-100">
            {!editing && (
              <button
                type="button"
                disabled={busy}
                onClick={onStartEdit}
                title={t("taskPlan.editNote")}
                aria-label={t("taskPlan.editNote")}
                className="rounded p-1 text-slate-400 hover:bg-white/10 hover:text-slate-100"
              >
                <Pencil className="h-3 w-3" />
              </button>
            )}
            <button
              type="button"
              disabled={busy}
              onClick={onDelete}
              title={t("taskPlan.deleteNote")}
              aria-label={t("taskPlan.deleteNote")}
              className="rounded p-1 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          </div>
        </div>

        {editing ? (
          <div className="mt-2.5">
            <div className="mb-2 flex flex-wrap items-center gap-2">
              <input
                type="date"
                value={draftDate}
                onChange={(e) => setDraftDate(e.target.value)}
                className="ui-input h-7 px-2 text-tiny"
              />
              {milestoneChip}
              {keyPointChip}
            </div>
            <textarea
              rows={3}
              value={draftText}
              onChange={(e) => setDraftText(e.target.value)}
              className="ui-input w-full resize-y px-2.5 py-2 text-caption leading-relaxed"
            />
            <div className="mt-2 flex justify-end gap-1.5">
              <button
                type="button"
                onClick={onCancelEdit}
                className="ui-btn flex h-7 items-center gap-1 px-2.5 text-micro"
              >
                <X className="h-3 w-3" />
                {t("taskPlan.cancel")}
              </button>
              <button
                type="button"
                disabled={busy || !draftText.trim()}
                onClick={() =>
                  onSave(
                    draftText,
                    draftDate || note.noteDate,
                    draftMilestone,
                    draftKeyPoint,
                  )
                }
                className="ui-btn ui-btn-primary flex h-7 items-center gap-1 px-3 text-micro disabled:opacity-40"
              >
                <Check className="h-3 w-3" />
                {t("taskPlan.save")}
              </button>
            </div>
          </div>
        ) : (
          <>
            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
              {milestoneChip}
              {keyPointChip}
            </div>
            <p className="mt-2 whitespace-pre-wrap break-words text-caption leading-relaxed text-slate-100/90">
              {note.content}
            </p>
          </>
        )}
      </div>
    </div>
  );
}
