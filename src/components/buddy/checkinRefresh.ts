import { invoke } from "@tauri-apps/api/core";
import type { BuddyAccount } from "./BuddyPanel.model";

/** `buddy_checkin` 返回值（前端真正消费的字段）。 */
export interface BuddyCheckinResponse {
  success?: boolean;
  already?: boolean;
  inactive?: boolean;
  retryable?: boolean;
  message?: string;
  credit?: number | null;
  streak_days?: number | null;
  is_streak_day?: boolean | null;
  reward?: unknown;
}

/** 签到成功的账号定位信息：平台兼容 `codebuddy-cn` / `codebuddy_cn` 两种写法。 */
export interface BuddyCheckinTarget {
  accountId: string;
  platform: string;
}

/** 后端接受两种 CN 写法；界面平台 id 与账号快照里可能各用一种。 */
export function normalizeBuddyPlatform(platform: string): string {
  const value = platform.trim().toLowerCase();
  return value === "codebuddy_cn" ? "codebuddy-cn" : value;
}

function accountKey(account: { platform: string; accountId?: string; id?: string }): string {
  return `${normalizeBuddyPlatform(account.platform)}:${account.accountId ?? account.id ?? ""}`;
}

function readNumber(value: unknown): number {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string") {
    const parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : 0;
  }
  return 0;
}

/** 官方有时把积分放在 `reward` 里；优先取顶层 `credit`。 */
export function checkinCredit(res: BuddyCheckinResponse): number {
  const direct = readNumber(res.credit);
  if (direct > 0) return direct;
  if (typeof res.reward !== "object" || res.reward === null || Array.isArray(res.reward)) return 0;
  return readNumber((res.reward as Record<string, unknown>).credit);
}

/** 决定手动签到提示文案；积分只在确实拿到正积分时出现。 */
export function buddyCheckinMessageKey(res: BuddyCheckinResponse): string {
  if (res.inactive) return "inactive";
  if (res.already) return checkinCredit(res) > 0 ? "alreadyWithCredit" : "already";
  if (res.success) return checkinCredit(res) > 0 ? "successWithCredit" : "success";
  return "failed";
}

/** 按平台 + id 定向替换账号，保留原顺序；新账号追加到末尾。 */
export function mergeBuddyAccounts(current: BuddyAccount[], incoming: BuddyAccount[]): BuddyAccount[] {
  if (incoming.length === 0) return current;
  const merged = [...current];
  const indexes = new Map(merged.map((account, index) => [accountKey(account), index]));
  for (const account of incoming) {
    const key = accountKey(account);
    const index = indexes.get(key);
    if (index === undefined) {
      indexes.set(key, merged.length);
      merged.push(account);
    } else {
      merged[index] = account;
    }
  }
  return merged;
}

/** 只依赖 invoke 签名，测试时可注入替身，不必依赖 Tauri 运行时。 */
export type BuddyUsageInvoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

/**
 * 逐个账号回查用量/额度并落回本地快照。
 * 单个账号失败只返回 null：不能拖住其余成功账号的刷新。
 */
export async function queryCheckinAccounts(
  targets: BuddyCheckinTarget[],
  invokeImpl: BuddyUsageInvoke = invoke,
): Promise<BuddyAccount[]> {
  const seen = new Set<string>();
  const unique = targets.filter((target) => {
    const key = accountKey(target);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  const results = await Promise.all(unique.map(async (target) => {
    try {
      return await invokeImpl("buddy_query_usage", {
        platform: target.platform,
        accountId: target.accountId,
      }) as BuddyAccount;
    } catch {
      return null;
    }
  }));
  return results.filter((account): account is BuddyAccount => account !== null);
}
