import type { TaskItem, TaskStatus } from "./types";

export type TaskFilter = "default" | "not_started" | "completed" | "archived" | "all";

export interface OutlineRow {
  task: TaskItem;
  depth: number;
  hasChildren: boolean;
  childCount: number;
  /** 仅作为匹配节点的祖先上下文出现（自身不匹配当前筛选） */
  contextOnly: boolean;
}

export function matchesFilter(status: TaskStatus, filter: TaskFilter): boolean {
  if (filter === "all") return true;
  if (filter === "default") return status !== "archived";
  return status === filter;
}

function sortSiblings(list: TaskItem[]): TaskItem[] {
  return [...list].sort(
    (a, b) => a.sortOrder - b.sortOrder || a.createdAt.localeCompare(b.createdAt),
  );
}

/** 父引用指向不存在的节点时按顶层处理，避免孤儿任务在树上消失。 */
export function childrenMapOf(tasks: TaskItem[]): Map<string | null, TaskItem[]> {
  const ids = new Set(tasks.map((t) => t.id));
  const map = new Map<string | null, TaskItem[]>();
  for (const t of tasks) {
    const key = t.parentId && ids.has(t.parentId) && t.parentId !== t.id ? t.parentId : null;
    const arr = map.get(key);
    if (arr) arr.push(t);
    else map.set(key, [t]);
  }
  for (const [k, list] of map) map.set(k, sortSiblings(list));
  return map;
}

/**
 * 把任务列表展平成带层级深度的大纲行。
 * - 按 filter / search 过滤时自动带上命中节点的祖先链，避免父子关系断裂。
 * - 支持折叠 collapsedIds，内置 visited 防循环引用死循环。
 */
export function buildVisibleRows(
  tasks: TaskItem[],
  options: { filter: TaskFilter; search?: string; collapsedIds?: ReadonlySet<string> },
): OutlineRow[] {
  const { filter, search = "", collapsedIds } = options;
  const keyword = search.trim().toLowerCase();
  const childrenMap = childrenMapOf(tasks);
  const byId = new Map(tasks.map((t) => [t.id, t]));

  const selfMatches = (t: TaskItem) =>
    matchesFilter(t.status, filter) &&
    (!keyword || t.title.toLowerCase().includes(keyword));

  const visibleIds = new Set<string>();
  for (const t of tasks) {
    if (!selfMatches(t)) continue;
    visibleIds.add(t.id);
    let cursor = t.parentId;
    const guard = new Set<string>([t.id]);
    while (cursor && !guard.has(cursor)) {
      guard.add(cursor);
      visibleIds.add(cursor);
      cursor = byId.get(cursor)?.parentId ?? null;
    }
  }

  // 先标记「不折叠时从根可达」的可见节点，防止把折叠隐藏的后代误当孤儿补到顶层。
  const reachable = new Set<string>();
  const markReachable = (id: string) => {
    if (reachable.has(id)) return;
    reachable.add(id);
    for (const kid of childrenMap.get(id) ?? []) {
      if (visibleIds.has(kid.id)) markReachable(kid.id);
    }
  };
  for (const root of childrenMap.get(null) ?? []) {
    if (visibleIds.has(root.id)) markReachable(root.id);
  }

  const rows: OutlineRow[] = [];
  const visited = new Set<string>();
  const visit = (node: TaskItem, depth: number) => {
    if (visited.has(node.id) || !visibleIds.has(node.id)) return;
    visited.add(node.id);
    const allChildren = childrenMap.get(node.id) ?? [];
    const visibleChildren = allChildren.filter((c) => visibleIds.has(c.id) && !visited.has(c.id));
    rows.push({
      task: node,
      depth,
      hasChildren: visibleChildren.length > 0,
      childCount: allChildren.length,
      contextOnly: !selfMatches(node),
    });
    if (collapsedIds?.has(node.id)) return;
    for (const child of visibleChildren) visit(child, depth + 1);
  };

  for (const root of childrenMap.get(null) ?? []) visit(root, 0);
  // 防御数据里存在环：把根不可达的可见节点补成顶层，保证不丢任务。
  for (const t of tasks) {
    if (!reachable.has(t.id) && !visited.has(t.id) && visibleIds.has(t.id)) visit(t, 0);
  }
  return rows;
}

/** 返回所有含直接子任务的任务 id（升序去重），供「折叠全部」使用。 */
export function collectCollapsibleIds(tasks: TaskItem[]): string[] {
  const childrenMap = childrenMapOf(tasks);
  const ids: string[] = [];
  for (const [parentId, list] of childrenMap) {
    if (parentId && list.length > 0) ids.push(parentId);
  }
  return ids.sort();
}

/** 返回 root → … → 父任务 的祖先链（不含自身），用于面包屑。 */
export function ancestorChain(tasks: TaskItem[], taskId: string): TaskItem[] {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const chain: TaskItem[] = [];
  const guard = new Set<string>([taskId]);
  let cursor = byId.get(taskId)?.parentId ?? null;
  while (cursor && !guard.has(cursor)) {
    guard.add(cursor);
    const parent = byId.get(cursor);
    if (!parent) break;
    chain.unshift(parent);
    cursor = parent.parentId ?? null;
  }
  return chain;
}

/** 可选父任务列表：排除自身及所有后代（防止循环父子关系），带树形缩进。 */
export function candidateParentOptions(
  tasks: TaskItem[],
  selfId: string | null,
): Array<{ task: TaskItem; depth: number }> {
  const childrenMap = childrenMapOf(tasks);
  const excluded = new Set<string>();
  const queue: string[] = [];
  if (selfId) {
    excluded.add(selfId);
    queue.push(selfId);
    while (queue.length) {
      const cur = queue.shift()!;
      for (const kid of childrenMap.get(cur) ?? []) {
        if (!excluded.has(kid.id)) {
          excluded.add(kid.id);
          queue.push(kid.id);
        }
      }
    }
  }
  const out: Array<{ task: TaskItem; depth: number }> = [];
  const visit = (item: TaskItem, depth: number) => {
    if (!excluded.has(item.id)) out.push({ task: item, depth });
    for (const kid of childrenMap.get(item.id) ?? []) visit(kid, depth + 1);
  };
  for (const root of childrenMap.get(null) ?? []) visit(root, 0);
  return out;
}
