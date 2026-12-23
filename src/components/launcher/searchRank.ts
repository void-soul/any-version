import { matchPinyin, pinyinFull, pinyinInitials } from "./pinyin";
import type { Item } from "./types";

/**
 * 启动项与关键词的匹配档位（越小越相关），未命中返回 null。
 *
 * 命中范围与原先的过滤条件完全一致（名称/备注支持拼音，目标路径只做子串），
 * 这里只额外区分「命中得有多准」，供搜索结果排序：回车启动的是第一条，
 * 名称完全一致的项目不该排在「路径里碰巧含这个词」的项目后面。
 */
export function launcherMatchRank(item: Pick<Item, "name" | "data">, query: string): number | null {
  const q = query.trim().toLowerCase();
  if (!q) return null;
  const name = item.name.toLowerCase();
  if (name === q) return 0;
  if (name.startsWith(q)) return 1;
  if (pinyinInitials(item.name).toLowerCase().startsWith(q) || pinyinFull(item.name).startsWith(q)) return 2;
  if (matchPinyin(item.name, q)) return 3;
  if (matchPinyin(item.data.remark ?? "", q)) return 4;
  if ((item.data.target ?? "").toLowerCase().includes(q)) return 5;
  return null;
}

/** 过滤并按「匹配档位 → 启动次数 → 最近启动」排序；完全同分时保持原有顺序。 */
export function rankLauncherItems<T extends Pick<Item, "name" | "data">>(items: readonly T[], query: string): T[] {
  const ranked: { item: T; rank: number }[] = [];
  for (const item of items) {
    const rank = launcherMatchRank(item, query);
    if (rank !== null) ranked.push({ item, rank });
  }
  return ranked
    .sort(
      (a, b) =>
        a.rank - b.rank ||
        (b.item.data.openNumber ?? 0) - (a.item.data.openNumber ?? 0) ||
        (b.item.data.lastOpen ?? 0) - (a.item.data.lastOpen ?? 0),
    )
    .map((entry) => entry.item);
}
