import { parseQuotaItems, summarizeQuota, type BuddyAccount } from "./BuddyPanel.model";
import { mergeCreditSegments, segmentsFromQuotaItems, type CreditSegment } from "./quota";

export interface AccountQuota {
  summary: ReturnType<typeof summarizeQuota>;
  /** 原始积分段（轮换建议用） */
  segments: CreditSegment[];
  /** 同一礼包已合并、按到期先后排序（展示用） */
  mergedSegments: CreditSegment[];
}

const cache = new WeakMap<object, AccountQuota>();

/**
 * 账号额度的解析结果，按 `quotaRaw` 对象缓存。
 *
 * 账号列表每次重渲染（输入搜索词、勾选、30 秒倒计时）都会逐行取额度，汇总与排序
 * 还要各取一遍；`quotaRaw` 来自 IPC、从不原地修改，刷新用量会换成新对象，
 * 所以按引用缓存不会读到旧值，旧对象释放后缓存也随之回收。
 */
export function accountQuota(account: Pick<BuddyAccount, "quotaRaw">): AccountQuota {
  const raw = account.quotaRaw;
  const key = typeof raw === "object" && raw !== null ? raw : null;
  const cached = key && cache.get(key);
  if (cached) return cached;
  const items = parseQuotaItems(raw);
  const segments = segmentsFromQuotaItems(items);
  const quota = { summary: summarizeQuota(items), segments, mergedSegments: mergeCreditSegments(segments) };
  if (key) cache.set(key, quota);
  return quota;
}
