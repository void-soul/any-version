import { useTranslation } from "react-i18next";
import type { BuddyAccount, BuddyGrowthOverview } from "./BuddyPanel.model";
import { buddyAccountDisplayName } from "./accountDisplayName";

type GrowthStreak = NonNullable<BuddyGrowthOverview["streak"]>;
type ManualRunner = (accountId: string, accountPlatform: string) => void;

/**
 * 签到页的手动入口 UI 片段。
 *
 * 抽成独立组件的原因：`useBuddyCheckin.tsx` 在 `scripts/large-file-baseline.json` 的
 * 存量白名单里（只许收缩），2026-12-05 新增的 UI 不能继续堆在它里面（AUDIT-049）。
 */

/** 连续活跃档位：「可领取」渲染成按钮（此前只有文案 = UI 死胡同）。 */
export function BuddyStreakTiers({
  streak,
  claimingTier,
  onClaim,
}: {
  streak: GrowthStreak;
  claimingTier: string | null;
  onClaim: (tier: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center gap-3 pl-1 flex-wrap">
      {streak.tiers.map((tier) =>
        tier.status === "available" ? (
          <button
            key={tier.key}
            type="button"
            disabled={claimingTier === tier.key}
            onClick={() => onClaim(tier.key)}
            className="text-micro px-1.5 py-0.5 rounded border border-emerald-500/40 text-emerald-300 hover:bg-emerald-500/10 disabled:opacity-50 cursor-pointer"
          >
            {tier.key}
            {claimingTier === tier.key
              ? t("buddy.growth.streakClaiming")
              : t("buddy.growth.streakClaim")}
          </button>
        ) : (
          <span
            key={tier.key}
            className={tier.status === "claimed" ? "text-emerald-400" : "text-slate-500"}
          >
            {tier.key}
            {t(`buddy.growth.tierStatus.${tier.status}`, { defaultValue: tier.status })}
          </span>
        ),
      )}
      {streak.nextTierRemaining != null && streak.nextTier && (
        <span className="text-slate-500">
          {t("buddy.growth.streakNextTier", {
            tier: streak.nextTier,
            days: streak.nextTierRemaining,
          })}
        </span>
      )}
      {streak.makeupCards != null && (
        <span className="text-slate-500">
          {t("buddy.growth.streakMakeup", { count: streak.makeupCards })}
        </span>
      )}
    </div>
  );
}

/** 单账号手动签到按钮（账号状态卡内，CN 平台也可用）。 */
export function BuddyManualCheckinButton({
  acc,
  busyId,
  onRun,
}: {
  acc: BuddyAccount;
  busyId: string | null;
  onRun: ManualRunner;
}) {
  const { t } = useTranslation();
  return (
    <div className="pl-[18px]">
      <button
        type="button"
        disabled={busyId === acc.id}
        onClick={() => onRun(acc.id, acc.platform)}
        className="text-micro px-1.5 py-0.5 rounded border border-white/10 text-slate-300 hover:border-[var(--module-accent)] hover:text-[var(--module-accent)] disabled:opacity-50 cursor-pointer"
      >
        {busyId === acc.id ? t("buddy.manualCheckin.running") : t("buddy.manualCheckin.button")}
      </button>
    </div>
  );
}

/**
 * CodeBuddy CN 账号的手动签到区块。
 *
 * 自动签到/派出仍只认 WorkBuddy，但 `buddy_checkin` 在命令层对 CN 可用 ——
 * 此前 CN 侧既无自动也无手动入口（该命令是死代码）。
 */
export function BuddyManualCheckinSection({
  accounts,
  busyId,
  onRun,
}: {
  accounts: BuddyAccount[];
  busyId: string | null;
  onRun: ManualRunner;
}) {
  const { t } = useTranslation();
  const cnAccounts = accounts.filter((a) => a.platform !== "workbuddy");
  if (cnAccounts.length === 0) return null;
  return (
    <div className="mt-3 pt-3 border-t border-white/5">
      <div className="text-micro text-slate-500 mb-1.5">{t("buddy.manualCheckin.cnTitle")}</div>
      <div className="grid grid-cols-4 gap-1.5 items-start">
        {cnAccounts.map((acc) => (
          <div data-ctx-row
            key={acc.id}
            className="rounded-ctl border border-white/5 bg-black/20 px-2.5 py-2 min-w-0"
          >
            <div className="text-tiny text-slate-200 truncate mb-1.5" title={acc.email || acc.nickname || acc.id}>
              {buddyAccountDisplayName(acc)}
            </div>
            <button
              type="button"
              disabled={busyId === acc.id}
              onClick={() => onRun(acc.id, acc.platform)}
              className="text-micro px-1.5 py-0.5 rounded border border-white/10 text-slate-300 hover:border-[var(--module-accent)] hover:text-[var(--module-accent)] disabled:opacity-50 cursor-pointer"
            >
              {busyId === acc.id
                ? t("buddy.manualCheckin.running")
                : t("buddy.manualCheckin.button")}
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
