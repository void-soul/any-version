// 桌面整理容器的分组/排序纯函数（含单测，见 containerGroups.test.ts）。
import type { DesktopItem } from "./desktopApi";

export const ALL_TAB = "__all__";
export const UNGROUPED_TAB = "__ungrouped__";

export interface ContainerGroup {
  id: string;
  name: string;
}

export interface ContainerConfig {
  groups: ContainerGroup[];
  /** itemPath → groupId；指向不存在分组的记录视为未分组并会在刷新时清理 */
  assignments: Record<string, string>;
  /** 手动顺序（itemPath 列表） */
  order: string[];
}

export const EMPTY_CONTAINER_CONFIG: ContainerConfig = {
  groups: [],
  assignments: {},
  order: [],
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** 解析组件 config 中的容器配置（容错损坏字段）。 */
export function parseContainerConfig(config: unknown): ContainerConfig {
  if (!isRecord(config)) return EMPTY_CONTAINER_CONFIG;
  const groups: ContainerGroup[] = [];
  const seenGroupIds = new Set<string>();
  if (Array.isArray(config.groups)) {
    for (const raw of config.groups) {
      if (!isRecord(raw)) continue;
      const id = typeof raw.id === "string" ? raw.id.trim() : "";
      const name = typeof raw.name === "string" ? raw.name.trim() : "";
      if (!id || !name || seenGroupIds.has(id)) continue;
      seenGroupIds.add(id);
      groups.push({ id, name });
    }
  }
  const assignments: Record<string, string> = {};
  if (isRecord(config.assignments)) {
    for (const [path, groupId] of Object.entries(config.assignments)) {
      if (typeof groupId === "string" && seenGroupIds.has(groupId)) {
        assignments[path] = groupId;
      }
    }
  }
  const order: string[] = [];
  const seenOrder = new Set<string>();
  if (Array.isArray(config.order)) {
    for (const raw of config.order) {
      if (typeof raw === "string" && raw && !seenOrder.has(raw)) {
        seenOrder.add(raw);
        order.push(raw);
      }
    }
  }
  return { groups, assignments, order };
}

function sanitizeName(name: string): string {
  return name.trim().slice(0, 32);
}

/** 新建分组；名称为空或重名时不创建，返回原配置。 */
export function createGroup(config: ContainerConfig, name: string, id?: string): ContainerConfig {
  const trimmed = sanitizeName(name);
  if (!trimmed) return config;
  const lower = trimmed.toLowerCase();
  if (config.groups.some((g) => g.name.toLowerCase() === lower)) return config;
  let nextId = id?.trim() || `g-${Date.now().toString(36)}${Math.floor(Math.random() * 1e4).toString(36)}`;
  while (config.groups.some((g) => g.id === nextId)) {
    nextId = `${nextId}-${Math.floor(Math.random() * 1e3).toString(36)}`;
  }
  return { ...config, groups: [...config.groups, { id: nextId, name: trimmed }] };
}

export function renameGroup(config: ContainerConfig, groupId: string, name: string): ContainerConfig {
  const trimmed = sanitizeName(name);
  if (!trimmed) return config;
  const lower = trimmed.toLowerCase();
  if (config.groups.some((g) => g.id !== groupId && g.name.toLowerCase() === lower)) return config;
  return {
    ...config,
    groups: config.groups.map((g) => (g.id === groupId ? { ...g, name: trimmed } : g)),
  };
}

/** 删除分组：组内成员回到未分组（删除对应 assignments）。 */
export function deleteGroup(config: ContainerConfig, groupId: string): ContainerConfig {
  if (!config.groups.some((g) => g.id === groupId)) return config;
  const assignments: Record<string, string> = {};
  for (const [path, gid] of Object.entries(config.assignments)) {
    if (gid !== groupId) assignments[path] = gid;
  }
  return {
    ...config,
    groups: config.groups.filter((g) => g.id !== groupId),
    assignments,
  };
}

/** 设置单项归属；groupId 为 null 表示移回未分组。 */
export function assignItem(
  config: ContainerConfig,
  itemPath: string,
  groupId: string | null,
): ContainerConfig {
  if (!itemPath) return config;
  const assignments = { ...config.assignments };
  if (groupId === null || groupId === UNGROUPED_TAB || groupId === ALL_TAB) {
    delete assignments[itemPath];
  } else if (config.groups.some((g) => g.id === groupId)) {
    assignments[itemPath] = groupId;
  } else {
    return config;
  }
  return { ...config, assignments };
}

/** 清理配置中已不存在的桌面项路径（文件被移走/删除后刷新）。 */
export function pruneConfig(config: ContainerConfig, existingPaths: Set<string>): ContainerConfig {
  let changed = false;
  const assignments: Record<string, string> = {};
  for (const [path, gid] of Object.entries(config.assignments)) {
    if (existingPaths.has(path)) {
      assignments[path] = gid;
    } else {
      changed = true;
    }
  }
  const order = config.order.filter((path) => existingPaths.has(path));
  if (order.length !== config.order.length) changed = true;
  if (!changed) return config;
  return { ...config, assignments, order };
}

export function tabOfItem(config: ContainerConfig, itemPath: string): string {
  const gid = config.assignments[itemPath];
  return gid && config.groups.some((g) => g.id === gid) ? gid : UNGROUPED_TAB;
}

/** 当前标签 + 搜索过滤，并按手动顺序排序（未在 order 中的项保持后端顺序排在后面）。 */
export function visibleItems(
  items: DesktopItem[],
  config: ContainerConfig,
  tab: string,
  search: string,
): DesktopItem[] {
  const keyword = search.trim().toLowerCase();
  const filtered = items.filter((item) => {
    if (tab !== ALL_TAB && tabOfItem(config, item.path) !== tab) return false;
    if (keyword && !item.name.toLowerCase().includes(keyword)) return false;
    return true;
  });
  const orderIndex = new Map<string, number>();
  config.order.forEach((path, index) => orderIndex.set(path, index));
  return filtered
    .map((item, index) => ({ item, index, rank: orderIndex.get(item.path) }))
    .sort((a, b) => {
      const ra = a.rank ?? Number.MAX_SAFE_INTEGER;
      const rb = b.rank ?? Number.MAX_SAFE_INTEGER;
      return ra === rb ? a.index - b.index : ra - rb;
    })
    .map((entry) => entry.item);
}

/**
 * 把 `dragged` 插到 `target` 之前（同一标签内拖拽排序），返回新的 order 列表。
 * 不在 order 中的可见项会按当前可见顺序补到末尾，避免丢项。
 */
export function reorderVisible(
  configOrder: string[],
  visiblePaths: string[],
  dragged: string,
  target: string,
): string[] {
  if (!dragged || !target || dragged === target) return [...configOrder];
  const result = configOrder.filter((path) => path !== dragged);
  for (const path of visiblePaths) {
    if (path !== dragged && !result.includes(path)) result.push(path);
  }
  const targetIndex = result.indexOf(target);
  if (targetIndex >= 0) {
    result.splice(targetIndex, 0, dragged);
  } else {
    result.push(dragged);
  }
  return result;
}
