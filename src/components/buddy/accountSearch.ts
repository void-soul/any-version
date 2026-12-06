import type { BuddyAccount } from "./BuddyPanel.model";
import { toggleSelectAll } from "./accountSelection";

/** Search display/identity fields only; credentials and raw responses are excluded. */
export function filterBuddyAccounts(accounts: BuddyAccount[], query: string): BuddyAccount[] {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return accounts;
  return accounts.filter((account) => {
    const fields = [account.remark, account.nickname, account.email, account.uid, account.id,
      account.enterpriseName, ...(account.tags ?? [])].filter(Boolean).map((value) => value!.toLowerCase());
    return terms.every((term) => fields.some((value) => value.includes(term)));
  });
}

/** 搜索结果全选/取消全选：与三个页签共用同一套勾选语义。 */
export function toggleSearchResultSelection(accounts: BuddyAccount[], selected: Set<string>): Set<string> {
  return toggleSelectAll(selected, accounts.map((account) => account.id));
}
