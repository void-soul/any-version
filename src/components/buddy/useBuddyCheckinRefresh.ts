import { useCallback } from "react";
import type { Dispatch, SetStateAction } from "react";
import type { BuddyAccount } from "./BuddyPanel.model";
import { mergeBuddyAccounts, normalizeBuddyPlatform, queryCheckinAccounts, type BuddyCheckinTarget } from "./checkinRefresh";

/** 把已回查的账号写进三处快照；纯函数形式便于脱离 React 上下文单测。 */
export async function applyRefreshedAccounts({
  updated,
  setWbAccounts,
  setManualAccounts,
  onAccountsSynced,
  loadGrowth,
  growthTargetId,
}: {
  updated: BuddyAccount[];
  setWbAccounts: Dispatch<SetStateAction<BuddyAccount[]>>;
  setManualAccounts: Dispatch<SetStateAction<BuddyAccount[]>>;
  onAccountsSynced: (accounts: BuddyAccount[]) => void;
  loadGrowth: (accountId: string | null, force?: boolean) => Promise<void>;
  growthTargetId: string | null;
}) {
  if (updated.length === 0) return;
  const wb = updated.filter((account) => normalizeBuddyPlatform(account.platform) === "workbuddy");
  if (wb.length > 0) setWbAccounts((prev) => mergeBuddyAccounts(prev, wb));
  setManualAccounts((prev) => mergeBuddyAccounts(prev, updated));
  onAccountsSynced(updated);
  const growthId = growthTargetId && wb.some((account) => account.id === growthTargetId)
    ? growthTargetId
    : null;
  if (growthId) await loadGrowth(growthId, true);
}

/**
 * 签到成功后的定向刷新：只回查成功账号，不重拉整张账号表。
 * 抽成 hook 是因为 `useBuddyCheckin.tsx` 在 AUDIT-049 存量基线里只许收缩。
 */
export function useBuddyCheckinRefresh({
  setWbAccounts,
  setManualAccounts,
  onAccountsSynced,
  loadGrowth,
  growthTargetId,
}: {
  setWbAccounts: Dispatch<SetStateAction<BuddyAccount[]>>;
  setManualAccounts: Dispatch<SetStateAction<BuddyAccount[]>>;
  onAccountsSynced: (accounts: BuddyAccount[]) => void;
  loadGrowth: (accountId: string | null, force?: boolean) => Promise<void>;
  growthTargetId: string | null;
}) {
  const refreshSuccessAccounts = useCallback(async (targets: BuddyCheckinTarget[]) => {
    if (targets.length === 0) return;
    const updated = await queryCheckinAccounts(targets);
    await applyRefreshedAccounts({
      updated, setWbAccounts, setManualAccounts, onAccountsSynced, loadGrowth, growthTargetId,
    });
  }, [growthTargetId, loadGrowth, onAccountsSynced, setManualAccounts, setWbAccounts]);

  return { refreshSuccessAccounts };
}
