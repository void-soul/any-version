import { invoke } from "@tauri-apps/api/core";

export type TaskStatus = "not_started" | "completed" | "archived";
export type ContactRole = "contact" | "owner";

export interface TaskItem {
  id: string;
  title: string;
  status: TaskStatus;
  parentId: string | null;
  scheduledDate: string | null;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
  completedAt: string | null;
}

export interface CreateTaskInput {
  title: string;
  parentId?: string | null;
  scheduledDate?: string | null;
}

export interface TaskNote {
  id: string;
  taskId: string;
  content: string;
  noteDate: string;
  createdAt: string;
  updatedAt: string;
}

export interface TaskContact {
  id: string;
  taskId: string;
  role: ContactRole;
  name: string;
  remark: string;
  createdAt: string;
}

export interface TaskAttachment {
  id: string;
  taskId: string;
  fileName: string;
  filePath: string;
  sizeBytes: number;
  createdAt: string;
}

export interface TaskOperationLog {
  id: string;
  taskId: string;
  action: string;
  detail: string;
  createdAt: string;
}

export interface TaskDetail {
  task: TaskItem;
  notes: TaskNote[];
  contacts: TaskContact[];
  attachments: TaskAttachment[];
  logs: TaskOperationLog[];
}

export const STATUS_ORDER: TaskStatus[] = ["not_started", "completed", "archived"];

export const STATUS_META: Record<
  TaskStatus,
  { key: string; badgeClass: string; dotClass: string }
> = {
  not_started: {
    key: "taskPlan.statusNotStarted",
    badgeClass: "bg-sky-500/15 text-sky-300",
    dotClass: "bg-sky-400",
  },
  completed: {
    key: "taskPlan.statusCompleted",
    badgeClass: "bg-emerald-500/15 text-emerald-300",
    dotClass: "bg-emerald-400",
  },
  archived: {
    key: "taskPlan.statusArchived",
    badgeClass: "bg-slate-500/15 text-slate-400",
    dotClass: "bg-slate-500",
  },
};

export function todayStr(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "-";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export const tasksApi = {
  init: () => invoke<void>("tasks_init"),
  listAll: () => invoke<TaskItem[]>("tasks_list_all"),
  getDetail: (id: string) => invoke<TaskDetail>("tasks_get_detail", { id }),
  create: (input: CreateTaskInput) => invoke<TaskItem>("tasks_create", { input }),
  updateTitle: (id: string, title: string) =>
    invoke<TaskItem>("tasks_update_title", { id, title }),
  setStatus: (id: string, status: TaskStatus) =>
    invoke<TaskItem>("tasks_set_status", { id, status }),
  setParent: (id: string, parentId: string | null) =>
    invoke<TaskItem>("tasks_set_parent", { id, parentId }),
  setDate: (id: string, scheduledDate: string | null) =>
    invoke<TaskItem>("tasks_set_date", { id, scheduledDate }),
  reorder: (parentId: string | null, ids: string[]) =>
    invoke<void>("tasks_reorder", { parentId, ids }),
  remove: (id: string) => invoke<void>("tasks_delete", { id }),
  addNote: (taskId: string, content: string, noteDate?: string | null) =>
    invoke<TaskNote>("tasks_add_note", { taskId, content, noteDate: noteDate ?? null }),
  updateNote: (id: string, content: string) =>
    invoke<TaskNote>("tasks_update_note", { id, content }),
  deleteNote: (id: string) => invoke<void>("tasks_delete_note", { id }),
  addContact: (taskId: string, role: ContactRole, name: string, remark?: string) =>
    invoke<TaskContact>("tasks_add_contact", { taskId, role, name, remark: remark || null }),
  removeContact: (id: string) => invoke<void>("tasks_remove_contact", { id }),
  addAttachments: (taskId: string, paths: string[]) =>
    invoke<TaskAttachment[]>("tasks_add_attachments", { taskId, paths }),
  removeAttachment: (id: string) => invoke<void>("tasks_remove_attachment", { id }),
  openAttachment: (id: string) => invoke<void>("tasks_open_attachment", { id }),
  revealAttachment: (id: string) => invoke<void>("tasks_reveal_attachment", { id }),
};
