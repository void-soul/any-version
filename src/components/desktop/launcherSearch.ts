/**
 * 桌面「启动组件」的类目分组与高级搜索纯逻辑。
 *
 * 口径说明（与启动模块 LauncherPanel 保持一致但更适合小组件）：
 * - 分组按**顶级类目**（启动模块的类目页签口径）：一个顶级类目 = 一个可折叠分组；
 *   子类目体现在条目副标题上，避免小组件里出现几十个碎分组。
 * - 搜索时切**扁平结果**并标注完整类目路径，方便在窄小窗口里定位。
 * - 高级搜索复用启动模块的拼音匹配（matchPinyin）：名称/备注/目标路径都参与，
 *   被标记 excludeSearch 的类目（及其子类目）整体排除。
 */
import { launcherMatchRank, rankLauncherItems } from "../launcher/searchRank";
import type { Classification, Item } from "../launcher/types";

/** 找不到所属分类时的分组键（未归类）。 */
export const UNCATEGORIZED_KEY = "__uncategorized__";

/** 搜索结果里最多保留的本机文件条数。 */
export const FILE_SEARCH_LIMIT = 20;

export interface LauncherGroup {
  /** 稳定分组键：顶级类目 id（字符串）或 UNCATEGORIZED_KEY。 */
  key: string;
  /** 顶级类目 id；未归类为 null。 */
  classificationId: number | null;
  /** 分组标题（顶级类目名；未归类时由调用方填兜底文案）。 */
  label: string;
  /** 组内条目（已按最近使用排序）。 */
  items: Item[];
}

/** 把分类树摊平成 id → 分类 的映射（后端返回的是带 childList 的树）。 */
export function buildClassificationMap(
  classifications: Classification[] | null | undefined,
): Map<number, Classification> {
  const map = new Map<number, Classification>();
  const walk = (nodes: Classification[]) => {
    for (const node of nodes) {
      if (!node || typeof node.id !== "number") continue;
      if (!map.has(node.id)) map.set(node.id, node);
      if (node.childList?.length) walk(node.childList);
    }
  };
  walk(classifications ?? []);
  return map;
}

/** 从自身分类一路回溯到根，返回 [根, …, 自身]。 */
export function classificationChain(
  classificationId: number | null | undefined,
  map: Map<number, Classification>,
): Classification[] {
  const chain: Classification[] = [];
  let node = classificationId != null ? map.get(classificationId) : undefined;
  let guard = 0;
  while (node && guard++ < 100) {
    chain.unshift(node);
    node = node.parentId != null ? map.get(node.parentId) : undefined;
  }
  return chain;
}

/** 顶级类目 id（自身就是根时返回自身；找不到分类返回 null）。 */
export function rootClassificationId(
  classificationId: number | null | undefined,
  map: Map<number, Classification>,
): number | null {
  const chain = classificationChain(classificationId, map);
  return chain.length ? chain[0].id : null;
}

/** 类目完整路径（根 → 自身）的名称数组。 */
export function classificationPath(
  classificationId: number | null | undefined,
  map: Map<number, Classification>,
): string[] {
  return classificationChain(classificationId, map).map((node) => node.name);
}

/** 条目相对顶级类目的子类目链（不含顶级类目本身）。 */
export function itemSubPath(item: Item, map: Map<number, Classification>): string[] {
  return classificationChain(item.classificationId, map)
    .slice(1)
    .map((node) => node.name);
}

/** 类目（自身或任一祖先）被标记 excludeSearch 时，该类目下的条目不参与搜索。 */
export function isExcludedFromSearch(
  classificationId: number | null | undefined,
  map: Map<number, Classification>,
): boolean {
  return classificationChain(classificationId, map).some((node) =>
    Boolean(node.data?.excludeSearch),
  );
}

/** 排序口径与启动模块一致：最近使用 → 启动次数 → 手动顺序 → 名称。 */
export function sortLauncherItems(items: Item[]): Item[] {
  return [...items].sort(
    (a, b) =>
      (b.data.lastOpen ?? 0) - (a.data.lastOpen ?? 0) ||
      (b.data.openNumber ?? 0) - (a.data.openNumber ?? 0) ||
      a.order - b.order ||
      a.name.localeCompare(b.name),
  );
}

/** 单条目是否命中关键词（名称/目标/备注，名称与备注支持拼音首字母）。 */
export function matchesItemQuery(item: Item, query: string): boolean {
  return !query.trim() || launcherMatchRank(item, query) !== null;
}

/**
 * 按关键词过滤启动项：排除 excludeSearch 类目，再按匹配程度排序（与启动模块同一套规则）。
 * 空关键词时返回按最近使用排序的全部条目（不做 excludeSearch 过滤——
 * excludeSearch 只约束「搜索」，不影响正常浏览）。
 */
export function filterItemsByQuery(
  items: Item[],
  query: string,
  map: Map<number, Classification>,
): Item[] {
  const q = query.trim();
  if (!q) return sortLauncherItems(items);
  return rankLauncherItems(
    items.filter((item) => !isExcludedFromSearch(item.classificationId, map)),
    q,
  );
}

/** 按顶级类目分组（未归类单独一组，恒排在最后）。 */
export function groupItemsByCategory(
  items: Item[],
  map: Map<number, Classification>,
): LauncherGroup[] {
  const buckets = new Map<string, LauncherGroup>();
  for (const item of items) {
    const rootId = rootClassificationId(item.classificationId, map);
    const key = rootId != null ? String(rootId) : UNCATEGORIZED_KEY;
    let group = buckets.get(key);
    if (!group) {
      group = {
        key,
        classificationId: rootId ?? null,
        label: rootId != null ? map.get(rootId)?.name ?? "" : "",
        items: [],
      };
      buckets.set(key, group);
    }
    group.items.push(item);
  }
  const groups = [...buckets.values()];
  for (const group of groups) group.items = sortLauncherItems(group.items);
  groups.sort((a, b) => {
    if (a.classificationId === null) return b.classificationId === null ? 0 : 1;
    if (b.classificationId === null) return -1;
    const orderA = map.get(a.classificationId)?.order ?? 0;
    const orderB = map.get(b.classificationId)?.order ?? 0;
    return orderA - orderB || a.label.localeCompare(b.label);
  });
  return groups;
}

/** 每个分组默认渲染的条数：超出部分由「显示其余」按需展开，不静默丢弃。 */
export const GROUP_PREVIEW_LIMIT = 40;

/** 取分组当前应渲染的条目与剩余条数（组内已按最近使用排序，留下的是最常用的）。 */
export function visibleGroupItems(
  group: LauncherGroup,
  expanded: boolean,
): { items: Item[]; hidden: number } {
  if (expanded || group.items.length <= GROUP_PREVIEW_LIMIT) return { items: group.items, hidden: 0 };
  return {
    items: group.items.slice(0, GROUP_PREVIEW_LIMIT),
    hidden: group.items.length - GROUP_PREVIEW_LIMIT,
  };
}

/** 从组件配置里读出被折叠的分组键列表。 */
export function readCollapsedGroups(
  config: Record<string, unknown> | null | undefined,
): string[] {
  const raw = config?.collapsedGroups;
  if (!Array.isArray(raw)) return [];
  return raw.filter((value): value is string => typeof value === "string");
}

/** 折叠状态切换（返回新数组，不改原数组）。 */
export function toggleCollapsedGroup(collapsed: string[], key: string): string[] {
  return collapsed.includes(key)
    ? collapsed.filter((item) => item !== key)
    : [...collapsed, key];
}

/** 本机文件搜索请求参数（与启动模块 file_search_request 同口径）。 */
export function buildFileSearchOptions(query: string): {
  query: string;
  limit: number;
  drives: string[];
  kind: string;
  exts: string[];
} {
  return {
    query: query.trim(),
    limit: FILE_SEARCH_LIMIT,
    drives: [],
    kind: "all",
    exts: [],
  };
}
