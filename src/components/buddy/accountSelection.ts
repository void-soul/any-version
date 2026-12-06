// 三个账号页签（CodeBuddy CN / WorkBuddy / CodeBuddy CLI）共用的勾选逻辑。
//
// 勾选语义必须完全一致：点复选框切换单行、工具条「全选」按当前列表取反、
// 批量操作只看勾选集合 —— 三处行为不同就会让用户在同一屏里踩坑。

/** 勾选/取消勾选某一行。 */
export function toggleSelection(selected: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(selected);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

/** 是否已全选（空列表不算全选，否则「全选」按钮永远没得按）。 */
export function isAllSelected(selected: ReadonlySet<string>, ids: readonly string[]): boolean {
  return ids.length > 0 && ids.every((id) => selected.has(id));
}

/** 全选/取消全选：已全选则清空，否则勾上给定的全部 id。 */
export function toggleSelectAll(selected: ReadonlySet<string>, ids: readonly string[]): Set<string> {
  return isAllSelected(selected, ids) ? new Set<string>() : new Set(ids);
}
