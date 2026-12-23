import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, KeyRound, Pin, RefreshCw } from "lucide-react";
import {
  formatCode,
  generateCode,
  otpDisplayPeriod,
  otpGenerationStep,
  remainingSeconds,
  type OtpToken,
} from "../OtpPanel.model";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { copyTextSafely, openModuleSafely } from "./widgetUtils";

interface CachedCode {
  code: string;
  step: number;
}

/** OTP 小组件：实时生成验证码并显示倒计时，点击复制并计入使用次数。 */
export default function OtpWidget() {
  const { t } = useTranslation();
  const [tokens, setTokens] = useState<OtpToken[]>([]);
  const [codes, setCodes] = useState<Record<number, CachedCode>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const inFlight = useRef(new Set<string>());

  const refresh = useCallback(() => {
    invoke<OtpToken[]>("otp_list")
      .then((list) => {
        setTokens(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.otp.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 30000);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    for (const token of tokens) {
      const step = otpGenerationStep(token, now);
      const cached = codes[token.id];
      if (cached && cached.step === step) continue;
      const key = `${token.id}:${step}`;
      if (inFlight.current.has(key)) continue;
      inFlight.current.add(key);
      void generateCode(token, now).then((code) => {
        inFlight.current.delete(key);
        setCodes((prev) => ({ ...prev, [token.id]: { code, step } }));
      });
    }
  }, [tokens, now, codes]);

  const copyToken = (token: OtpToken) => {
    const code = codes[token.id]?.code;
    if (!code || code === "ERROR") return;
    copyTextSafely(code)
      .then(() => {
        setCopiedId(token.id);
        window.setTimeout(() => setCopiedId((cur) => (cur === token.id ? null : cur)), 1500);
        invoke("otp_mark_copied", { id: token.id }).catch((err) =>
          reportInvokeError(err, "desktop.otp.markCopied"),
        );
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.otp.copy",
          notify: true,
          message: t("desktop.otp.copyFailed"),
        }),
      );
  };

  const sortedTokens = useMemo(
    () => [...tokens].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.createdAt - a.createdAt),
    [tokens],
  );

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.otp.count", { count: tokens.length })}
        </span>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={refresh}
          className="ml-auto flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && tokens.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.otp.loadFailed")}
          </div>
        ) : loading && tokens.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : sortedTokens.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <KeyRound className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.otp.empty")}</div>
            <button
              type="button"
              onClick={() => openModuleSafely("otp", "desktop.otp.open", t("desktop.openModuleFailed"))}
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.otp.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {sortedTokens.map((token) => {
              const cached = codes[token.id];
              const code = cached?.code ?? "------";
              const isHotp = token.tokenType.toUpperCase() === "HOTP";
              const period = otpDisplayPeriod(token);
              const remain = remainingSeconds(token, now);
              const percent = isHotp ? 0 : Math.min(100, Math.max(0, (remain / period) * 100));
              const expired = remain <= 5;
              return (
                <button
                  key={token.id}
                  type="button"
                  disabled={!cached || code === "ERROR"}
                  onClick={() => copyToken(token)}
                  className="group flex w-full flex-col gap-1 rounded-ctl border border-white/5 bg-white/[0.03] px-2 py-1.5 text-left transition-colors hover:border-white/15 hover:bg-white/[0.06] disabled:cursor-default"
                  title={t("desktop.otp.copyCode")}
                >
                  <span className="flex w-full items-center gap-1.5">
                    {token.pinned && <Pin className="h-3 w-3 shrink-0 text-amber-400" />}
                    <span className="min-w-0 flex-1 truncate text-caption font-medium text-slate-200">
                      {token.issuer || t("desktop.otp.unknown")}
                    </span>
                    <span className="shrink-0 text-tiny tabular-nums text-slate-500">
                      {token.account}
                    </span>
                  </span>
                  <span className="flex w-full items-center gap-2">
                    <span className="select-text font-mono text-title font-semibold tracking-wider text-slate-100">
                      {code === "ERROR" ? "— — —" : formatCode(code)}
                    </span>
                    {copiedId === token.id ? (
                      <Check className="h-3.5 w-3.5 text-emerald-400" />
                    ) : null}
                    {!isHotp && (
                      <span className="ml-auto flex items-center gap-1.5">
                        <span
                          className={`text-micro tabular-nums ${
                            expired ? "text-rose-300" : "text-slate-500"
                          }`}
                        >
                          {remain}s
                        </span>
                        <span className="h-1 w-12 overflow-hidden rounded-full bg-white/10">
                          <span
                            className={`block h-full rounded-full transition-[width] duration-500 ${
                              expired ? "bg-rose-400/80" : "bg-[var(--module-accent,#ff2d95)]"
                            }`}
                            style={{ width: `${percent}%` }}
                          />
                        </span>
                      </span>
                    )}
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
