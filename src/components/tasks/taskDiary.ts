import type { TaskNote } from "./types";

export type DiaryFilter = "all" | "milestone" | "keyPoint";

export interface DiaryStats {
  total: number;
  milestone: number;
  keyPoint: number;
}

export function diaryStats(notes: TaskNote[]): DiaryStats {
  return {
    total: notes.length,
    milestone: notes.filter((n) => n.isMilestone).length,
    keyPoint: notes.filter((n) => n.isKeyPoint).length,
  };
}

/** 按日记日期倒序、同日期按创建时间倒序返回筛选结果（不修改原数组）。 */
export function filterAndSortNotes(notes: TaskNote[], filter: DiaryFilter): TaskNote[] {
  return notes
    .filter((n) => (filter === "all" ? true : filter === "milestone" ? n.isMilestone : n.isKeyPoint))
    .slice()
    .sort((a, b) => b.noteDate.localeCompare(a.noteDate) || b.createdAt.localeCompare(a.createdAt));
}

export type NoteTone = "both" | "milestone" | "keyPoint" | "plain";

export function noteTone(note: Pick<TaskNote, "isMilestone" | "isKeyPoint">): NoteTone {
  if (note.isMilestone && note.isKeyPoint) return "both";
  if (note.isMilestone) return "milestone";
  if (note.isKeyPoint) return "keyPoint";
  return "plain";
}

export function weekdayOf(dateStr: string, locale: string): string {
  const d = new Date(`${dateStr}T00:00:00`);
  if (Number.isNaN(d.getTime())) return "";
  return new Intl.DateTimeFormat(locale.startsWith("zh") ? "zh-CN" : "en-US", {
    weekday: "short",
  }).format(d);
}

export const NOTE_CARD_TONE_CLASS: Record<NoteTone, string> = {
  both: "border-amber-400/30 bg-gradient-to-br from-amber-500/[0.09] via-white/[0.02] to-violet-500/[0.08]",
  milestone: "border-amber-400/25 bg-amber-500/[0.06]",
  keyPoint: "border-violet-400/25 bg-violet-500/[0.06]",
  plain: "border-white/10 bg-white/[0.025] hover:bg-white/[0.04]",
};

export const NOTE_NODE_TONE_CLASS: Record<NoteTone, string> = {
  both: "border-amber-300/50 bg-gradient-to-br from-amber-400 to-violet-400 text-slate-950",
  milestone: "border-amber-300/40 bg-amber-400/20 text-amber-200",
  keyPoint: "border-violet-300/40 bg-violet-400/20 text-violet-200",
  plain: "border-white/15 bg-white/10 text-slate-300",
};
