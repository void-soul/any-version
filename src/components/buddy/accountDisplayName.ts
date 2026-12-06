import type { BuddyAccount } from "./BuddyPanel.model";

export function buddyAccountOriginalName(account: BuddyAccount): string {
  return account.nickname?.trim() || account.email || account.uid || "unknown";
}

export function buddyAccountDisplayName(account: BuddyAccount): string {
  return account.remark?.trim() || buddyAccountOriginalName(account);
}
