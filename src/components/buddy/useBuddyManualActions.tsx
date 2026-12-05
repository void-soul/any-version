import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { Dispatch, SetStateAction } from "react";
import type { BuddyAccount } from "./BuddyPanel.model";

/**
 * 手动签到 / 连续档位领取的动作与忙碌态。
 *
 * 抽成独立 hook 的原因：`useBuddyCheckin.tsx` 在 `scripts/large-file-baseline.json` 的
 * 存量白名单里（只许收缩），2026-12-05 新增的手动入口不能继续堆在它里面（AUDIT-049）。
 *
 * 两个动作都接上了此前前端零调用的命令：
 * - `buddy_checkin`（单账号手动签到，CN 平台也可用）；
 * - `buddy_growth_streak_claim`（连续活跃档位领取，「可领取」此前只有文案没有按钮）。
 */
export function useBuddyManualActions({
  setMessage,
  showMsg,
}: {
  setMessage: Dispatch<SetStateAction<{ ok: boolean; text: string } | null>>;
  showMsg: (ok: boolean, text: string) => void;
}) {
  const { t } = useTranslation();
  const [claimingTier, setClaimingTier] = useState<string | null>(null);
  const [manualCheckinId, setManualCheckinId] = useState<string | null>(null);

  // 409 = 该档位已领取，按成功终态处理（后端已归一为 alreadyClaimed）。
  const claimStreakTier = async (
    target: BuddyAccount | undefined,
    tier: string,
    after: (target: BuddyAccount) => Promise<void>,
  ) => {
    if (!target) return;
    setClaimingTier(tier);
    setMessage(null);
    try {
      const res = await invoke<{ success?: boolean; alreadyClaimed?: boolean; message?: string }>(
        "buddy_growth_streak_claim",
        { platform: target.platform, accountId: target.id, tier },
      );
      showMsg(
        true,
        res?.alreadyClaimed
          ? t("buddy.growth.streakAlreadyClaimed")
          : t("buddy.growth.streakClaimed"),
      );
      await after(target);
    } catch (e) {
      showMsg(false, String(e));
    } finally {
      setClaimingTier(null);
    }
  };

  // 与「立即签到（整批 force）」分开：这里只打一个账号，不受 3 秒账号间隔约束。
  const runManualCheckin = async (
    accountId: string,
    accountPlatform: string,
    after: () => Promise<void>,
  ) => {
    setManualCheckinId(accountId);
    setMessage(null);
    try {
      const res = await invoke<{
        success?: boolean;
        already?: boolean;
        inactive?: boolean;
        message?: string;
      }>("buddy_checkin", { platform: accountPlatform, accountId });
      if (res?.inactive) {
        showMsg(false, res.message || t("buddy.manualCheckin.inactive"));
      } else if (res?.already) {
        showMsg(true, t("buddy.manualCheckin.already"));
      } else if (res?.success) {
        showMsg(true, t("buddy.manualCheckin.success"));
      } else {
        showMsg(false, res?.message || t("buddy.manualCheckin.failed"));
      }
      await after();
    } catch (e) {
      showMsg(false, String(e));
    } finally {
      setManualCheckinId(null);
    }
  };

  return { claimingTier, manualCheckinId, claimStreakTier, runManualCheckin };
}
