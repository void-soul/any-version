import type { BuddyAccount } from "./BuddyPanel.model";

export function buddyAccountOriginalName(account: BuddyAccount): string {
  return account.nickname?.trim() || account.email || account.uid || "unknown";
}

export function buddyAccountDisplayName(account: BuddyAccount): string {
  return account.remark?.trim() || buddyAccountOriginalName(account);
}

/** 按账号 id 反查当前展示名（备注 > 昵称 > 邮箱 > uid），供日历/日志等归档记录使用。 */
export function buddyAccountDisplayNameById(
  accounts: ReadonlyArray<BuddyAccount>,
  accountId: string,
  fallback?: string | null,
): string {
  const account = accounts.find((item) => item.id === accountId);
  if (account) return buddyAccountDisplayName(account);
  return fallback?.trim() || accountId;
}
