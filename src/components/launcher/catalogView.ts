import type { Classification, Item } from "./types";

/** 聚合分类：跨全部分类挑选项目，按启动次数 / 最近启动 / 名称排序后取前 N 个。 */
export function selectAggregateItems(items: readonly Item[], category: Classification | undefined): Item[] {
  const limit = Math.max(1, category?.data?.aggregateItemCount ?? 20);
  const sort = category?.data?.aggregateSort || "openNumber";
  const opened = (item: Item) => item.data.openNumber ?? 0;
  const last = (item: Item) => item.data.lastOpen ?? 0;
  // 「最常打开 / 最近启动」只聚合真正启动过的项目；按名称排序时展示全部
  const list = items.filter((item) => sort === "name" || opened(item) > 0 || last(item) > 0);
  if (sort === "name") list.sort((a, b) => a.name.localeCompare(b.name, "zh-Hans-CN"));
  else if (sort === "lastOpen") list.sort((a, b) => last(b) - last(a));
  else list.sort((a, b) => opened(b) - opened(a) || last(b) - last(a));
  return list.slice(0, limit);
}

/** 父分类 id → 直接子分类（保持原顺序），避免递归渲染时每个分组都全表扫描。 */
export function groupChildCategories(classifications: readonly Classification[]): Map<number, Classification[]> {
  const map = new Map<number, Classification[]>();
  for (const category of classifications) {
    if (category.parentId == null) continue;
    const siblings = map.get(category.parentId);
    if (siblings) siblings.push(category);
    else map.set(category.parentId, [category]);
  }
  return map;
}
