import type { Item, ItemCheckResult } from "./types";

/**
 * 把检测结果合并回项目列表（后端已落库，这里让前端内存与之一致）。
 *
 * 「清理无效」的数量与「只显示有效项目」都读 `data.exists`，不合并的话刚检测完
 * 就点清理，确认框会写 0 个，后端却真的删掉了 N 个。
 * 停止检测时 results 只含已检测的部分，其余项目保持原样。
 */
export function applyCheckResults(items: Item[], results: readonly ItemCheckResult[]): Item[] {
  if (results.length === 0) return items;
  const byId = new Map(results.map((result) => [result.itemId, result]));
  return items.map((item) => {
    const result = byId.get(item.id);
    if (!result) return item;
    return {
      ...item,
      name: result.title || item.name,
      data: { ...item.data, exists: result.exists, icon: result.icon || item.data.icon },
    };
  });
}
