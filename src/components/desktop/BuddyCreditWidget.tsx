import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, Copy, Eye, EyeOff, Loader2, LogIn, RefreshCw } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import {
  accountCreditSegments,
  parseQuotaItems,
  summarizeQuota,
  type BuddyAccount,
} from "../buddy/BuddyPanel.model";
import {
  formatQuotaNumber,
  mergeCreditSegments,
  segmentDaysLeft,
  sortCreditSegments,
  summarizeCreditSegments,
} from "../buddy/quota";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { copyTextSafely } from "./widgetUtils";

/** 顶部选项卡：Work（WorkBuddy）与 Code（CodeBuddy CN），值与后端平台 id 一致。 */
const PLATFORM_TABS = [
  { id: "workbuddy", labelKey: "desktop.buddyCredit.tabWork" },
  { id: "codebuddy-cn", labelKey: "desktop.buddyCredit.tabCode" },
] as const;
const DEFAULT_PLATFORM = "workbuddy";

interface AccountCard {
  id: string;
  label: string;
  email: string;
  remain: number;
  total: number;
  unlimited: boolean;
  hasData: boolean;
  daysLeft: number | null;
}

/** Buddy 账号小组件：顶部选项卡切换 Work/Code，点击账号列表直接切换当前账号并展示积分。 */
export default function BuddyCreditWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const savedPlatform =
    typeof widget.config.platform === "string" ? widget.config.platform : "";
  const initialPlatform = PLATFORM_TABS.some((tab) => tab.id === savedPlatform)
    ? savedPlatform
    : DEFAULT_PLATFORM;
  const [platform, setPlatform] = useState<string>(initialPlatform);
  const [currentId, setCurrentId] = useState<string | null>(null);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const hideZero = widget.config.hideZero === true;
  const [accounts, setAccounts] = useState<BuddyAccount[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  // 平台连切时丢弃过期响应，避免慢请求覆盖新平台的数据
  const requestSeq = useRef(0);
  const platformRef = useRef(platform);
  platformRef.current = platform;

  const refresh = useCallback((target?: string) => {
    const next = target ?? platformRef.current;
    const seq = ++requestSeq.current;
    setRefreshing(true);
    Promise.all([
      invoke<BuddyAccount[]>("buddy_list_accounts", { platform: next }),
      invoke<string | null>("buddy_get_current_account_id", { platform: next }),
    ])
      .then(([list, current]) => {
        if (seq !== requestSeq.current) return;
        setAccounts(list);
        setCurrentId(current);
        setError("");
      })
      .catch((err) => {
        if (seq !== requestSeq.current) return;
        setError(String(err));
        reportInvokeError(err, "desktop.buddyCredit.listAccounts");
      })
      .finally(() => {
        if (seq !== requestSeq.current) return;
        setLoading(false);
        setRefreshing(false);
      });
  }, []);

  useVisibleInterval(() => refresh(), 60000);

  useEffect(() => {
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  // 布局事件带回的配置优先（面板侧改动、其它窗口改动都能同步）
  useEffect(() => {
    if (!savedPlatform || savedPlatform === platform) return;
    if (!PLATFORM_TABS.some((tab) => tab.id === savedPlatform)) return;
    setPlatform(savedPlatform);
    setCurrentId(null);
    setAccounts([]);
    setLoading(true);
    refresh(savedPlatform);
  }, [savedPlatform]); // eslint-disable-line react-hooks/exhaustive-deps

  const switchPlatform = (next: string) => {
    if (!next || next === platform) return;
    setPlatform(next);
    setCurrentId(null);
    setAccounts([]);
    setLoading(true);
    setError("");
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, platform: next })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyCredit.savePlatform",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
    refresh(next);
  };

  const switchAccount = (accountId: string) => {
    if (!accountId || accountId === currentId || switchingId) return;
    const targetPlatform = platform;
    setSwitchingId(accountId);
    invoke<[string, unknown]>("buddy_switch_account", {
      platform: targetPlatform,
      accountId,
    })
      .then(() => invoke<string | null>("buddy_get_current_account_id", { platform: targetPlatform }))
      .then((current) => {
        if (platformRef.current !== targetPlatform) return;
        setCurrentId(current);
        refresh(targetPlatform);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyCredit.switchAccount",
          notify: true,
          message: t("desktop.buddyCredit.switchFailed"),
        }),
      )
      .finally(() => setSwitchingId(null));
  };

  const toggleHideZero = () => {
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, hideZero: !hideZero })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyCredit.saveHideZero",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  const copyAccount = (card: AccountCard) => {
    copyTextSafely(card.email || card.label)
      .then(() => {
        setCopiedId(card.id);
        window.setTimeout(() => setCopiedId((cur) => (cur === card.id ? null : cur)), 1400);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyCredit.copyAccount",
          notify: true,
          message: t("desktop.buddyCredit.copyFailed"),
        }),
      );
  };

  const openBuddy = () => {
    desktopApi.openModule("buddy").catch((err) => reportInvokeError(err, "desktop.buddyCredit.open"));
  };

  const snapshot = useMemo(() => {
    const cards: AccountCard[] = [];
    const allSegments = [];
    let unlimitedAny = false;
    for (const account of accounts) {
      const summary = summarizeQuota(parseQuotaItems(account.quotaRaw));
      const segments = sortCreditSegments(
        mergeCreditSegments(accountCreditSegments(account)),
      );
      allSegments.push(...segments);
      if (summary.unlimited) unlimitedAny = true;
      const nextExpiring = segments.find((segment) => segment.expiresAt != null) ?? null;
      cards.push({
        id: account.id,
        label: account.remark || account.nickname || account.email || account.id,
        email: account.email || "",
        remain: summary.remain,
        total: summary.total,
        unlimited: summary.unlimited,
        hasData: summary.hasData,
        daysLeft: nextExpiring ? segmentDaysLeft(nextExpiring) : null,
      });
    }
    const merged = summarizeCreditSegments(mergeCreditSegments(allSegments));
    const visibleCards = hideZero
      ? cards.filter((card) => card.unlimited || (card.hasData && card.remain > 0))
      : cards;
    return {
      cards: visibleCards,
      totalCards: accounts.length,
      totalRemain: merged.remain,
      totalCapacity: merged.total,
      unlimitedAny,
    };
  }, [accounts, hideZero]);

  const totalPercent =
    !snapshot.unlimitedAny && snapshot.totalCapacity > 0
      ? Math.min(100, Math.max(0, (snapshot.totalRemain / snapshot.totalCapacity) * 100))
      : 0;

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 py-1.5">
        <div className="flex h-6 shrink-0 items-center gap-0.5 rounded-ctl bg-white/5 p-0.5">
          {PLATFORM_TABS.map((tab) => (
            <button
              key={tab.id}
              type="button"
              aria-pressed={platform === tab.id}
              onClick={() => switchPlatform(tab.id)}
              className={`h-5 rounded-ctl px-2 text-tiny transition-colors ${
                platform === tab.id
                  ? "bg-white/15 text-slate-100"
                  : "text-slate-400 hover:text-slate-200"
              }`}
            >
              {t(tab.labelKey)}
            </button>
          ))}
        </div>
        <div className="min-w-0 flex-1" />
        <button
          type="button"
          aria-pressed={hideZero}
          title={t("desktop.buddyCredit.hideZero")}
          aria-label={t("desktop.buddyCredit.hideZero")}
          onClick={toggleHideZero}
          className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl transition-colors ${
            hideZero
              ? "bg-white/15 text-slate-200"
              : "text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          {hideZero ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
        </button>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={() => refresh()}
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? "animate-spin" : ""}`} />
        </button>
      </div>
      <div className="shrink-0 rounded-card border border-white/5 bg-white/[0.03] px-2.5 py-2">
        <div className="flex items-baseline gap-2">
          <span className="text-tiny text-slate-400">{t("desktop.buddyCredit.remain")}</span>
          <span className="text-lg font-semibold tabular-nums text-slate-100">
            {snapshot.unlimitedAny
              ? t("desktop.buddyCredit.unlimited")
              : formatQuotaNumber(snapshot.totalRemain)}
          </span>
          {!snapshot.unlimitedAny && snapshot.totalCapacity > 0 && (
            <span className="text-tiny tabular-nums text-slate-500">
              / {formatQuotaNumber(snapshot.totalCapacity)}
            </span>
          )}
          <button
            type="button"
            onClick={openBuddy}
            className="ml-auto rounded-ctl px-1.5 h-6 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            {t("desktop.buddyCredit.openBuddy")}
          </button>
        </div>
        {!snapshot.unlimitedAny && snapshot.totalCapacity > 0 && (
          <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-emerald-400/80 transition-[width] duration-500"
              style={{ width: `${totalPercent}%` }}
            />
          </div>
        )}
      </div>
      <div className="desktop-widget-scroll mt-1.5 min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && accounts.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.buddyCredit.loadFailed")}
          </div>
        ) : loading && accounts.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : snapshot.cards.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {hideZero && snapshot.totalCards > 0
              ? t("desktop.buddyCredit.allHidden")
              : t("desktop.buddyCredit.empty")}
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {snapshot.cards.map((card) => {
              const percent =
                !card.unlimited && card.total > 0
                  ? Math.min(100, Math.max(0, (card.remain / card.total) * 100))
                  : 0;
              const isCurrent = card.id === currentId;
              const isSwitching = card.id === switchingId;
              const switchable = !isCurrent && !switchingId;
              return (
                <div
                  key={card.id}
                  role="button"
                  tabIndex={switchable ? 0 : -1}
                  aria-disabled={!switchable}
                  title={
                    isCurrent
                      ? t("desktop.buddyCredit.current")
                      : isSwitching
                        ? t("desktop.buddyCredit.switching")
                        : t("desktop.buddyCredit.switchHint")
                  }
                  onClick={() => switchAccount(card.id)}
                  onKeyDown={(event) => {
                    if (event.target !== event.currentTarget) return;
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      switchAccount(card.id);
                    }
                  }}
                  className={`group rounded-ctl px-2 py-1.5 transition-colors ${
                    isCurrent
                      ? "bg-emerald-500/[0.08] ring-1 ring-inset ring-emerald-400/50"
                      : "cursor-pointer bg-white/[0.03] hover:bg-white/[0.07]"
                  }`}
                >
                  <div className="flex items-center gap-1.5">
                    <span
                      className="min-w-0 flex-1 truncate text-caption text-slate-200"
                      title={card.email || card.label}
                    >
                      {card.label}
                    </span>
                    {isCurrent ? (
                      <span className="flex shrink-0 items-center gap-0.5 rounded bg-emerald-500/15 px-1 text-micro text-emerald-300">
                        <Check className="h-2.5 w-2.5" />
                        {t("desktop.buddyCredit.current")}
                      </span>
                    ) : isSwitching ? (
                      <Loader2 className="h-3 w-3 shrink-0 animate-spin text-slate-400" />
                    ) : (
                      <LogIn className="h-3 w-3 shrink-0 text-slate-500 opacity-0 transition-opacity group-hover:opacity-100" />
                    )}
                    <button
                      type="button"
                      title={t("desktop.buddyCredit.copyAccount")}
                      aria-label={t("desktop.buddyCredit.copyAccount")}
                      onClick={(event) => {
                        event.stopPropagation();
                        copyAccount(card);
                      }}
                      className="flex h-5 w-5 shrink-0 items-center justify-center rounded-ctl text-slate-500 opacity-0 transition-opacity hover:bg-white/10 hover:text-slate-200 group-hover:opacity-100"
                    >
                      {copiedId === card.id ? (
                        <Check className="h-3 w-3 text-emerald-400" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                    </button>
                    <span className="shrink-0 text-caption font-semibold tabular-nums text-slate-100">
                      {card.unlimited
                        ? t("desktop.buddyCredit.unlimited")
                        : card.hasData
                          ? formatQuotaNumber(card.remain)
                          : "–"}
                    </span>
                  </div>
                  <div className="mt-1 flex items-center gap-2">
                    <div className="h-1 flex-1 overflow-hidden rounded-full bg-white/10">
                      <div
                        className={`h-full rounded-full ${card.remain <= 0 ? "bg-rose-400/80" : "bg-emerald-400/80"}`}
                        style={{ width: `${percent}%` }}
                      />
                    </div>
                    {card.daysLeft != null && (
                      <span
                        className={`shrink-0 text-micro ${
                          card.daysLeft <= 3 ? "text-rose-300" : "text-slate-500"
                        }`}
                      >
                        {t("desktop.buddyCredit.daysLeft", { days: card.daysLeft })}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
