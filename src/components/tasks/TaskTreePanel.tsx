import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Archive,
  ArchiveRestore,
  BookOpenText,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  Circle,
  CornerDownLeft,
  Flag,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import { buildVisibleRows, collectCollapsibleIds, type TaskFilter } from "./taskTree";
import { taskRowStyle } from "./taskColor";
import { STATUS_META, todayStr, type TaskItem } from "./types";

interface TaskTreePanelProps {
  tasks: TaskItem[];
  selectedId: string | null;
  filter: TaskFilter;
  search: string;
  onSelect: (id: string) => void;
  onToggleStatus: (task: TaskItem) => void;
  onQuickCreate: (title: string) => void;
  onAddChild: (parent: TaskItem) => void;
  onEdit: (task: TaskItem) => void;
  onToggleArchive: (task: TaskItem) => void;
  onDelete: (task: TaskItem) => void;
}

export function TaskTreePanel({
  tasks,
  selectedId,
  filter,
  search,
  onSelect,
  onToggleStatus,
  onQuickCreate,
  onAddChild,
  onEdit,
  onToggleArchive,
  onDelete,
}: TaskTreePanelProps) {
  const { t } = useTranslation();
  const [quickTitle, setQuickTitle] = useState("");
  const [collapsedIds, setCollapsedIds] = useState<Set<string>>(() => new Set());
  const today = todayStr();

  // 选中项切换时自动展开其祖先，避免选中项被折叠隐藏。
  useEffect(() => {
    if (!selectedId) return;
    setCollapsedIds((prev) => {
      if (prev.size === 0) return prev;
      const byId = new Map(tasks.map((item) => [item.id, item]));
      const next = new Set(prev);
      let cursor = byId.get(selectedId)?.parentId ?? null;
      const guard = new Set<string>();
      while (cursor && !guard.has(cursor)) {
        guard.add(cursor);
        next.delete(cursor);
        cursor = byId.get(cursor)?.parentId ?? null;
      }
      return next.size === prev.size ? prev : next;
    });
  }, [selectedId, tasks]);

  const rows = useMemo(
    () => buildVisibleRows(tasks, { filter, search, collapsedIds }),
    [tasks, filter, search, collapsedIds],
  );

  // 选中项变化后滚动到可见处（从桌面组件打开时它可能在视野外）；每次选中只滚一次。
  const listRef = useRef<HTMLDivElement>(null);
  const scrolledIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (scrolledIdRef.current === selectedId) return;
    const row = listRef.current?.querySelector("[data-selected]");
    if (!row) return;
    scrolledIdRef.current = selectedId;
    row.scrollIntoView({ block: "nearest" });
  }, [selectedId, rows]);

  const collapsibleIds = useMemo(() => collectCollapsibleIds(tasks), [tasks]);
  const allCollapsed =
    collapsibleIds.length > 0 && collapsibleIds.every((id) => collapsedIds.has(id));

  const toggleCollapse = (id: string) => {
    setCollapsedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleAll = () => {
    setCollapsedIds(allCollapsed ? new Set() : new Set(collapsibleIds));
  };

  const submitQuick = () => {
    const value = quickTitle.trim();
    if (!value) return;
    onQuickCreate(value);
    setQuickTitle("");
  };

  const iconBtn =
    "flex h-6 w-6 shrink-0 items-center justify-center rounded text-slate-400 hover:bg-white/10 hover:text-slate-100";

  return (
    <div className="flex h-full min-h-0 flex-col rounded-card border border-white/10 bg-white/[0.02]">
      <div className="shrink-0 border-b border-white/10 p-2.5">
        <div className="flex items-center gap-1.5">
          <input
            value={quickTitle}
            onChange={(e) => setQuickTitle(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.nativeEvent.isComposing) {
                e.preventDefault();
                submitQuick();
              }
            }}
            placeholder={t("taskPlan.quickAddPlaceholder")}
            className="ui-input h-8 min-w-0 flex-1 px-2.5 text-caption"
          />
          <button
            type="button"
            disabled={!quickTitle.trim()}
            onClick={submitQuick}
            title={t("taskPlan.add")}
            aria-label={t("taskPlan.add")}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-ctl bg-[var(--module-accent)] text-white disabled:opacity-40"
          >
            <CornerDownLeft className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={collapsibleIds.length === 0}
            onClick={toggleAll}
            title={allCollapsed ? t("taskPlan.expandAll") : t("taskPlan.collapseAll")}
            aria-label={allCollapsed ? t("taskPlan.expandAll") : t("taskPlan.collapseAll")}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-ctl border border-white/10 bg-white/5 text-slate-300 hover:bg-white/10 disabled:opacity-40"
          >
            {allCollapsed ? (
              <ChevronsUpDown className="h-3.5 w-3.5" />
            ) : (
              <ChevronsDownUp className="h-3.5 w-3.5" />
            )}
          </button>
        </div>
      </div>

      <div ref={listRef} className="min-h-0 flex-1 overflow-y-auto p-1.5">
        {rows.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-4 text-center text-caption text-slate-500">
            <span>{tasks.length === 0 ? t("taskPlan.empty") : t("taskPlan.emptyFilter")}</span>
          </div>
        ) : (
          rows.map((row) => {
            const { task, depth } = row;
            const selected = task.id === selectedId;
            const collapsed = collapsedIds.has(task.id);
            const done = task.status === "completed";
            const archived = task.status === "archived";
            const overdue =
              task.status === "not_started" && !!task.scheduledDate && task.scheduledDate < today;

            return (
              <div data-ctx-row
                key={task.id}
                data-selected={selected || undefined}
                className={`group relative mb-0.5 flex h-8 items-center gap-1 rounded-ctl border pr-1.5 transition-colors ${
                  selected
                    ? "border-[var(--module-accent)]/45 bg-[var(--module-accent-soft)]"
                    : "border-transparent hover:bg-white/[0.05]"
                } ${row.contextOnly ? "opacity-60" : ""}`}
                style={{ paddingLeft: `${6 + depth * 18}px`, ...taskRowStyle(task.color, selected) }}
              >
                {/* 竖向父子引导线 */}
                {Array.from({ length: depth }).map((_, lvl) => (
                  <span
                    key={lvl}
                    className="pointer-events-none absolute top-0 bottom-0 w-px bg-white/10"
                    style={{ left: `${6 + lvl * 18 + 12}px` }}
                  />
                ))}
                {depth > 0 && (
                  <span
                    className="pointer-events-none absolute h-px w-2.5 bg-white/15"
                    style={{ left: `${6 + (depth - 1) * 18 + 12}px`, top: "50%" }}
                  />
                )}

                {row.hasChildren ? (
                  <button
                    type="button"
                    onClick={() => toggleCollapse(task.id)}
                    title={collapsed ? t("taskPlan.expand") : t("taskPlan.collapse")}
                    aria-label={collapsed ? t("taskPlan.expand") : t("taskPlan.collapse")}
                    className="relative z-10 flex h-6 w-5 shrink-0 items-center justify-center rounded text-slate-400 hover:bg-white/10 hover:text-slate-100"
                  >
                    {collapsed ? <ChevronRight className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
                  </button>
                ) : (
                  <span className="h-5 w-5 shrink-0" aria-hidden="true" />
                )}

                <button
                  type="button"
                  onClick={() => onToggleStatus(task)}
                  title={done ? t("taskPlan.reopen") : archived ? t("taskPlan.unarchive") : t("taskPlan.markComplete")}
                  aria-label={done ? t("taskPlan.reopen") : t("taskPlan.markComplete")}
                  className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full transition-colors ${
                    done
                      ? "bg-emerald-500/20 text-emerald-300 hover:bg-emerald-500/30"
                      : archived
                        ? "text-slate-500 hover:text-slate-200"
                        : "text-slate-500 hover:text-emerald-300"
                  }`}
                >
                  {done ? (
                    <span className="flex h-4 w-4 items-center justify-center rounded-full bg-emerald-400 text-slate-950">
                      <Check className="h-3 w-3 stroke-[3]" />
                    </span>
                  ) : (
                    <Circle className="h-4 w-4" />
                  )}
                </button>

                <button
                  type="button"
                  onClick={() => onSelect(task.id)}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left"
                >
                  <span
                    className={`truncate text-caption ${
                      done
                        ? "text-slate-500 line-through"
                        : archived
                          ? "text-slate-500"
                          : "text-slate-100"
                    }`}
                    title={task.title}
                  >
                    {task.title}
                  </span>
                </button>

                {row.childCount > 0 && (
                  <span
                    className="shrink-0 rounded bg-white/5 px-1.5 text-micro tabular-nums text-slate-400"
                    title={t("taskPlan.subtasksCount", { count: row.childCount })}
                  >
                    {row.childCount}
                  </span>
                )}
                {task.milestoneCount > 0 && (
                  <span
                    className="flex shrink-0 items-center gap-0.5 rounded bg-amber-500/10 px-1 text-micro tabular-nums text-amber-300"
                    title={t("taskPlan.milestoneCountTitle", { count: task.milestoneCount })}
                    data-milestone-count={task.milestoneCount}
                  >
                    <Flag className="h-2.5 w-2.5" />
                    {task.milestoneCount}
                  </span>
                )}
                {task.noteCount > 0 && (
                  <span
                    className="flex shrink-0 items-center gap-0.5 rounded bg-white/5 px-1 text-micro tabular-nums text-slate-400"
                    title={t("taskPlan.notesCount", { count: task.noteCount })}
                    data-note-count={task.noteCount}
                  >
                    <BookOpenText className="h-3 w-3" />
                    {task.noteCount}
                  </span>
                )}
                {task.scheduledDate && (
                  <span
                    className={`shrink-0 rounded px-1 text-micro tabular-nums ${
                      overdue ? "bg-rose-500/15 text-rose-300" : "bg-white/5 text-slate-400"
                    }`}
                    title={task.scheduledDate}
                  >
                    {task.scheduledDate.slice(5)}
                  </span>
                )}
                {task.status !== "not_started" && (
                  <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${STATUS_META[task.status].dotClass}`} />
                )}

                {/* 悬浮在行尾、不参与布局：插入式显示会撑高行并挤压标题，鼠标划过时整棵树抖动 */}
                <div className="pointer-events-none absolute right-1 top-1/2 z-10 flex -translate-y-1/2 items-center gap-0.5 rounded-ctl bg-[var(--color-surface-panel)] opacity-0 group-hover:pointer-events-auto group-hover:opacity-100 group-has-[:focus-visible]:pointer-events-auto group-has-[:focus-visible]:opacity-100">
                  <button type="button" onClick={() => onAddChild(task)} title={t("taskPlan.addSubtask")} className={iconBtn}>
                    <Plus className="h-3.5 w-3.5" />
                  </button>
                  <button type="button" onClick={() => onEdit(task)} title={t("taskPlan.edit")} className={iconBtn}>
                    <Pencil className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleArchive(task)}
                    title={archived ? t("taskPlan.unarchive") : t("taskPlan.archive")}
                    className={iconBtn}
                  >
                    {archived ? <ArchiveRestore className="h-3 w-3" /> : <Archive className="h-3 w-3" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => onDelete(task)}
                    title={t("taskPlan.deleteTask")}
                    className={`${iconBtn} hover:text-rose-300`}
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
