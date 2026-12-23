import { useCallback, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, Copy, Play, RefreshCw, Square, Trash2 } from "lucide-react";
import { desktopApi } from "./desktopApi";
import {
  groupIntoRequests,
  summarize,
  type RequestLogEntry,
} from "../buddy/twoapiLogModel";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { copyTextSafely } from "./widgetUtils";

type Phase = "stopped" | "starting" | "running" | "failed";

interface TwoApiStatus {
  phase: Phase;
  port: number;
  lastError: string | null;
  account: string | null;
  modelCount: number;
  paused: boolean;
  pauseReason: string | null;
  pauseMessage: string | null;
}

const PHASE_LABEL_KEY: Record<Phase, string> = {
  stopped: "desktop.buddyTwoApi.phaseStopped",
  starting: "desktop.buddyTwoApi.phaseStarting",
  running: "desktop.buddyTwoApi.phaseRunning",
  failed: "desktop.buddyTwoApi.phaseFailed",
};

const PHASE_DOT_CLASS: Record<Phase, string> = {
  stopped: "bg-slate-500",
  starting: "bg-amber-400",
  running: "bg-emerald-400",
  failed: "bg-rose-400",
};

/** Buddy 2API 小组件：显示运行状态与请求汇总，支持启停、复制地址与查看/清空日志。 */
export default function BuddyTwoApiWidget() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<TwoApiStatus | null>(null);
  const [logs, setLogs] = useState<RequestLogEntry[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const [clearing, setClearing] = useState(false);

  const refresh = useCallback(() => {
    Promise.all([
      invoke<TwoApiStatus>("buddy2api_status"),
      invoke<RequestLogEntry[]>("buddy2api_request_logs"),
    ])
      .then(([nextStatus, nextLogs]) => {
        setStatus(nextStatus);
        setLogs(nextLogs);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.buddyTwoApi.refresh");
      });
  }, []);

  useVisibleInterval(refresh, 2000);

  const requestRows = useMemo(() => groupIntoRequests(logs), [logs]);
  const summary = useMemo(() => summarize(requestRows), [requestRows]);
  const recentRequests = useMemo(() => [...requestRows].reverse().slice(0, 4), [requestRows]);

  const run = (action: "start" | "stop") => {
    if (busy) return;
    setBusy(true);
    const promise =
      action === "start"
        ? invoke("buddy2api_start", { port: null })
        : invoke("buddy2api_stop");
    promise
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.buddyTwoApi.${action}`,
          notify: true,
          message: t("desktop.buddyTwoApi.operationFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const copyUrl = () => {
    if (!status || !status.port) return;
    copyTextSafely(`http://127.0.0.1:${status.port}`)
      .then(() => {
        setCopiedUrl(true);
        window.setTimeout(() => setCopiedUrl(false), 1400);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyTwoApi.copyUrl",
          notify: true,
          message: t("desktop.buddyTwoApi.copyFailed"),
        }),
      );
  };

  const clearLogs = () => {
    if (clearing) return;
    setClearing(true);
    invoke("buddy2api_clear_request_logs")
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.buddyTwoApi.clearLogs",
          notify: true,
          message: t("desktop.buddyTwoApi.clearFailed"),
        }),
      )
      .finally(() => setClearing(false));
  };

  const openTwoApi = () => {
    desktopApi.openModule("buddy").catch((err) => reportInvokeError(err, "desktop.buddyTwoApi.open"));
  };

  const phase: Phase = status?.phase ?? "stopped";
  const running = phase === "running" || phase === "starting";
  const pausedText = status?.paused
    ? status.pauseMessage || status.pauseReason || t("desktop.buddyTwoApi.paused")
    : "";

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className={`h-2 w-2 shrink-0 rounded-full ${PHASE_DOT_CLASS[phase]}`} />
        <span className="text-caption font-semibold text-slate-200">
          {t(PHASE_LABEL_KEY[phase])}
        </span>
        {status && phase !== "stopped" && (
          <button
            type="button"
            onClick={copyUrl}
            title={t("desktop.buddyTwoApi.copyUrl")}
            aria-label={t("desktop.buddyTwoApi.copyUrl")}
            className="flex items-center gap-1 rounded-ctl px-1 text-tiny tabular-nums text-slate-500 hover:bg-white/10 hover:text-slate-200"
          >
            :{status.port}
            {copiedUrl ? <Check className="h-3 w-3 text-emerald-400" /> : <Copy className="h-3 w-3" />}
          </button>
        )}
        {status?.paused && (
          <span className="truncate rounded bg-amber-500/15 px-1.5 text-tiny text-amber-300" title={pausedText}>
            {t("desktop.buddyTwoApi.paused")}
          </span>
        )}
        <div className="ml-auto flex items-center gap-1">
          <button
            type="button"
            title={t("desktop.refresh")}
            aria-label={t("desktop.refresh")}
            onClick={refresh}
            className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => run(running ? "stop" : "start")}
            className={`flex h-6 items-center gap-1 rounded-ctl px-2 text-tiny transition-colors disabled:opacity-40 ${
              running
                ? "bg-rose-500/15 text-rose-300 hover:bg-rose-500/25"
                : "bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25"
            }`}
          >
            {running ? <Square className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            {running ? t("desktop.buddyTwoApi.stop") : t("desktop.buddyTwoApi.start")}
          </button>
        </div>
      </div>

      {error && !status ? (
        <div className="flex flex-1 items-center justify-center text-caption text-slate-400">
          {t("desktop.buddyTwoApi.loadFailed")}
        </div>
      ) : (
        <>
          <div className="grid shrink-0 grid-cols-3 gap-1.5">
            <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
              <div className="text-micro text-slate-500">{t("desktop.buddyTwoApi.account")}</div>
              <div className="truncate text-caption text-slate-200" title={status?.account ?? ""}>
                {status?.account || "–"}
              </div>
            </div>
            <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
              <div className="text-micro text-slate-500">{t("desktop.buddyTwoApi.models")}</div>
              <div className="text-caption tabular-nums text-slate-200">{status?.modelCount ?? "–"}</div>
            </div>
            <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
              <div className="text-micro text-slate-500">{t("desktop.buddyTwoApi.requests")}</div>
              <div className="text-caption tabular-nums text-slate-200">{summary.total}</div>
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-3 text-tiny text-slate-400">
            <span>
              {t("desktop.buddyTwoApi.successRate")}{" "}
              <span className="tabular-nums text-slate-200">
                {summary.total > 0 ? `${Math.round(summary.successRate * 100)}%` : "–"}
              </span>
            </span>
            <span>
              {t("desktop.buddyTwoApi.credits")}{" "}
              <span className="tabular-nums text-slate-200">{summary.totalCredit.toFixed(2)}</span>
            </span>
            <button
              type="button"
              onClick={openTwoApi}
              className="ml-auto rounded-ctl px-1.5 h-6 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
            >
              {t("desktop.buddyTwoApi.open")}
            </button>
          </div>
          {status?.lastError && phase === "failed" && (
            <div className="shrink-0 truncate text-tiny text-rose-300" title={status.lastError}>
              {status.lastError}
            </div>
          )}
          {pausedText && (
            <div className="shrink-0 truncate text-tiny text-amber-300" title={pausedText}>
              {pausedText}
            </div>
          )}
          <div className="flex min-h-0 flex-1 flex-col rounded-card border border-white/5 bg-white/[0.02] px-1.5 py-1">
            <div className="flex shrink-0 items-center justify-between gap-1 px-0.5">
              <span className="text-micro font-semibold uppercase tracking-wide text-slate-500">
                {t("desktop.buddyTwoApi.recent")}
              </span>
              <button
                type="button"
                disabled={clearing || logs.length === 0}
                title={t("desktop.buddyTwoApi.clearLogs")}
                aria-label={t("desktop.buddyTwoApi.clearLogs")}
                onClick={clearLogs}
                className="flex h-5 w-5 items-center justify-center rounded-ctl text-slate-500 hover:bg-white/10 hover:text-rose-300 disabled:opacity-35"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            </div>
            <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
              {recentRequests.length === 0 ? (
                <div className="py-2 text-center text-micro text-slate-600">
                  {t("desktop.buddyTwoApi.noRequests")}
                </div>
              ) : (
                recentRequests.map((row) => (
                  <div
                    key={row.key}
                    className="flex items-center gap-1.5 rounded-ctl px-1 py-0.5 text-micro"
                  >
                    <span
                      className={`w-7 shrink-0 text-center tabular-nums ${
                        row.status === null
                          ? "text-slate-500"
                          : row.status >= 200 && row.status < 300
                            ? "text-emerald-300"
                            : "text-rose-300"
                      }`}
                    >
                      {row.status ?? "–"}
                    </span>
                    <span
                      className="min-w-0 flex-1 truncate text-slate-300"
                      title={row.error || row.model || row.path || ""}
                    >
                      {row.model || row.path || row.error || t("desktop.buddyTwoApi.unknownRequest")}
                    </span>
                    {row.durationMs !== null && (
                      <span className="shrink-0 tabular-nums text-slate-500">{row.durationMs}ms</span>
                    )}
                    {row.credit !== null && (
                      <span className="shrink-0 tabular-nums text-slate-400">
                        {row.credit.toFixed(2)}
                      </span>
                    )}
                  </div>
                ))
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}
