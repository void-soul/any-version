import { invoke } from "@tauri-apps/api/core";

// ─── 类型定义（与 src-tauri/src/commands/tasks/models.rs 一一对应） ───

export type TaskPriority = "low" | "medium" | "high" | "urgent";
/** 前三种为活动状态；deleted / abandoned 为非活动状态，默认不出现在列表。 */
export type TaskStatus = "not_started" | "in_progress" | "completed" | "deleted" | "abandoned";

export interface TaskItem {
  id: string;
  title: string;
  description: string;
  /** 详细内容（大段 markdown，弹窗编辑/预览） */
  detail: string;
  /** 预计完成时间 YYYY-MM-DD（精确到日），null 表示未设置 */
  scheduledDate: string | null;
  /** 父任务 ID，null 表示顶层任务 */
  parentId: string | null;
  /** 所属文件夹 ID，null 表示未分组 */
  folderId: string | null;
  /** 节点主题色和画布坐标 */
  color: string;
  positionX: number;
  positionY: number;
  priority: TaskPriority;
  /** 显式五态，与 status 同步（见 reconcileStatusProgress） */
  status: TaskStatus;
  /** 0-100，完成度 */
  progress: number;
  sortOrder: number;
  estimateMinutes: number;
  /** 逗号分隔 */
  tags: string;
  archived: boolean;
  createdAt: string;
  updatedAt: string;
  completedAt: string | null;
}

/** 任务文件夹（单层分组） */
export interface TaskFolder {
  id: string;
  name: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface TaskLogReference {
  id: string;
  logId: string;
  kind: "file" | "image" | "picky" | string;
  target: string;
  label: string;
}

export interface TaskLog {
  id: string;
  taskId: string;
  logDate: string;
  content: string;
  progressBefore: number;
  progressAfter: number;
  minutesSpent: number;
  references: TaskLogReference[];
  createdAt: string;
}

export interface TaskMoveRecord {
  id: string;
  taskId: string;
  fromStatus: string;
  fromProgress: number;
  fromDate: string | null;
  toStatus: string;
  toProgress: number;
  toDate: string | null;
  reason: string;
  movedAt: string;
}

export interface TaskSummary {
  date: string;
  total: number;
  completed: number;
  inProgress: number;
  pending: number;
  totalEstimate: number;
  totalSpent: number;
}

export interface DayStat {
  date: string;
  total: number;
  completed: number;
  inProgress: number;
  pending: number;
  minutesSpent: number;
}

/// 提醒弹窗用的精简任务项。
export interface TaskBrief {
  id: string;
  title: string;
  priority: string;
  progress: number;
  scheduledDate?: string | null;
}

export interface CreateTaskInput {
  title: string;
  description?: string;
  detail?: string;
  scheduledDate?: string | null;
  parentId?: string | null;
  color?: string;
  positionX?: number;
  positionY?: number;
  priority?: TaskPriority;
  status?: TaskStatus;
  progress?: number;
  estimateMinutes?: number;
  tags?: string;
}

export interface UpdateTaskInput {
  title?: string;
  description?: string;
  detail?: string;
  scheduledDate?: string | null;
  parentId?: string | null;
  color?: string;
  positionX?: number;
  positionY?: number;
  priority?: TaskPriority;
  estimateMinutes?: number;
  tags?: string;
  archived?: boolean;
  status?: TaskStatus;
  progress?: number;
  sortOrder?: number;
}

export interface TaskLogReferenceInput {
  kind: "file" | "image" | "picky" | string;
  target: string;
  label?: string;
}

export interface SetProgressInput {
  progress: number;
  logContent?: string;
  references?: TaskLogReferenceInput[];
  minutesSpent?: number;
  /** 未完成时把任务结转到该日期 */
  carryToDate?: string | null;
  moveReason?: string;
}

export interface MoveTaskInput {
  toDate?: string | null;
  toProgress?: number;
  reason?: string;
}

// ─── 画布贴纸（白板便签） ───

export interface TaskSticker {
  id: string;
  seriesId: string;
  content: string;
  /** 便签颜色（hex，如 #fef3c7 淡黄）。 */
  color: string;
  positionX: number;
  positionY: number;
  createdAt: string;
  updatedAt: string;
}

export interface CreateStickerInput {
  seriesId: string;
  content?: string;
  color?: string;
  positionX?: number;
  positionY?: number;
}

export interface UpdateStickerInput {
  content?: string;
  color?: string;
  positionX?: number;
  positionY?: number;
}

// ─── 状态与进度联动（必须与后端 reconcile_status_progress 保持一致） ───

export function statusFromProgress(progress: number): TaskStatus {
  if (progress >= 100) return "completed";
  if (progress > 0) return "in_progress";
  return "not_started";
}

export function progressForStatus(status: TaskStatus, progress: number): number {
  const p = Math.max(0, Math.min(100, Math.round(progress)));
  if (status === "not_started") return 0;
  if (status === "completed") return 100;
  if (status === "in_progress") return p === 0 || p >= 100 ? 1 : p;
  return p; // deleted / abandoned 冻结进度
}

export const ACTIVE_STATUSES: TaskStatus[] = ["not_started", "in_progress", "completed"];

// ─── UI 展示常量（交互强调色统一走 --module-accent，仅保留紧急/完成等语义色） ───

export const PRIORITY_META: Record<TaskPriority, { label: string; text: string; bg: string; dot: string }> = {
  urgent: { label: "紧急", text: "text-red-300", bg: "bg-red-500/10 border-red-500/25", dot: "bg-red-500" },
  high: { label: "高", text: "text-orange-300", bg: "bg-orange-500/10 border-orange-500/25", dot: "bg-orange-500" },
  medium: { label: "中", text: "text-[var(--module-accent)]", bg: "bg-[var(--module-accent-soft)] border-[var(--module-accent-ring)]", dot: "bg-[var(--module-accent)]" },
  low: { label: "低", text: "text-slate-400", bg: "bg-white/5 border-white/10", dot: "bg-slate-500" },
};

export const STATUS_ORDER: TaskStatus[] = [
  "in_progress",
  "not_started",
  "completed",
  "abandoned",
  "deleted",
];

export const STATUS_META: Record<TaskStatus, { key: string; text: string }> = {
  in_progress: { key: "taskPlan.statusInProgress", text: "text-[var(--module-accent)]" },
  not_started: { key: "taskPlan.statusNotStarted", text: "text-slate-400" },
  completed: { key: "taskPlan.statusCompleted", text: "text-emerald-400" },
  abandoned: { key: "taskPlan.statusAbandoned", text: "text-slate-500" },
  deleted: { key: "taskPlan.statusDeleted", text: "text-rose-400" },
};

/** 进度条配色：进行中走主题色，完成走成功绿，未开始为中性灰。 */
export function progressColor(progress: number): string {
  if (progress >= 100) return "bg-emerald-500";
  if (progress >= 60) return "bg-[var(--module-accent)]";
  if (progress > 0) return "bg-[var(--module-accent)]/60";
  return "bg-slate-600";
}

// ─── 日期工具（全部使用本地时间，避免 UTC 偏移导致跨天） ───

export function toDateStr(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function todayStr(): string {
  return toDateStr(new Date());
}

export function addDays(dateStr: string, delta: number): string {
  const [y, m, d] = dateStr.split("-").map(Number);
  const dt = new Date(y, m - 1, d);
  dt.setDate(dt.getDate() + delta);
  return toDateStr(dt);
}

/** 人类友好的日期标签：今天 / 明天 / 昨天 / 07-31 周五 */
export function humanDate(dateStr: string): string {
  const today = todayStr();
  if (dateStr === today) return "今天";
  if (dateStr === addDays(today, 1)) return "明天";
  if (dateStr === addDays(today, -1)) return "昨天";
  const [y, m, d] = dateStr.split("-").map(Number);
  const week = "日一二三四五六"[new Date(y, m - 1, d).getDay()];
  return `${m}月${d}日 周${week}`;
}

export function formatMinutes(min: number): string {
  if (!min) return "0m";
  const h = Math.floor(min / 60);
  const m = min % 60;
  return h ? (m ? `${h}h${m}m` : `${h}h`) : `${m}m`;
}

export function parseTags(tags: string): string[] {
  return tags.split(",").map((t) => t.trim()).filter(Boolean);
}

// ─── 后端调用封装 ───

export const tasksApi = {
  init: () => invoke<void>("tasks_init"),
  listAll: () => invoke<TaskItem[]>("tasks_list_all"),
  listByDate: (date: string | null, includeArchived = false) =>
    invoke<TaskItem[]>("tasks_list_by_date", { date, includeArchived }),
  listRange: (start: string, end: string) => invoke<TaskItem[]>("tasks_list_range", { start, end }),
  search: (keyword: string, includeArchived = false) =>
    invoke<TaskItem[]>("tasks_search", { keyword, includeArchived }),
  listOverdue: (before?: string) => invoke<TaskItem[]>("tasks_list_overdue", { before: before ?? null }),
  create: (input: CreateTaskInput) => invoke<TaskItem>("tasks_create", { input }),
  update: (id: string, input: UpdateTaskInput) => invoke<TaskItem>("tasks_update", { id, input }),
  setProgress: (id: string, input: SetProgressInput) => invoke<TaskItem>("tasks_set_progress", { id, input }),
  move: (id: string, input: MoveTaskInput) => invoke<TaskItem>("tasks_move", { id, input }),
  carryOver: (toDate?: string) => invoke<number>("tasks_carry_over", { toDate: toDate ?? null }),
  reorder: (ids: string[]) => invoke<void>("tasks_reorder", { input: { ids } }),
  setArchived: (id: string, archived: boolean) => invoke<void>("tasks_set_archived", { id, archived }),
  remove: (id: string) => invoke<void>("tasks_delete", { id }),
  listFolders: () => invoke<TaskFolder[]>("tasks_list_folders"),
  createFolder: (name: string) => invoke<TaskFolder>("tasks_create_folder", { input: { name } }),
  updateFolder: (id: string, name: string) => invoke<TaskFolder>("tasks_update_folder", { id, input: { name } }),
  deleteFolder: (id: string) => invoke<void>("tasks_delete_folder", { id }),
  moveToFolder: (id: string, folderId: string | null) =>
    invoke<TaskItem>("tasks_move_to_folder", { id, input: { folderId } }),
  addLog: (taskId: string, logDate: string, content: string, minutesSpent = 0, references: TaskLogReferenceInput[] = []) =>
    invoke<TaskLog>("tasks_add_log", { input: { taskId, logDate, content, minutesSpent, references } }),
  listLogs: (taskId: string) => invoke<TaskLog[]>("tasks_list_logs", { taskId }),
  listMoves: (taskId: string) => invoke<TaskMoveRecord[]>("tasks_list_moves", { taskId }),
  summary: (date: string) => invoke<TaskSummary>("tasks_summary", { date }),
  dayStats: (start: string, end: string) => invoke<DayStat[]>("tasks_day_stats", { start, end }),
};

// ─── 贴纸 API ───

export const stickersApi = {
  list: (seriesId: string) => invoke<TaskSticker[]>("tasks_list_stickers", { seriesId }),
  create: (input: CreateStickerInput) => invoke<TaskSticker>("tasks_create_sticker", { input }),
  update: (id: string, input: UpdateStickerInput) => invoke<TaskSticker>("tasks_update_sticker", { id, input }),
  remove: (id: string) => invoke<void>("tasks_delete_sticker", { id }),
};
