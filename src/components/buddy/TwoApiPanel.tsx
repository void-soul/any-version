import { reportInvokeError } from "../../utils/invokeOrReport";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
// Buddy → 2API 选项卡：启停 / 三项自检 / 客户端接入 / 端点自检
//
// 后端是内嵌在 kira 主进程的 axum 服务（buddy/twoapi），协议转换复用 src-tauri/src/proxy。
// 这里只做控制与展示；账号联动由后端两处完成：Buddy 面板切号时 `on_account_switched`
// 立刻热更新，在 WorkBuddy 客户端里自己切号则由服务运行期间的凭据巡查兜住（最坏 30s）。
import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, Copy, Play, Power, RefreshCw, Square, Trash2 } from "lucide-react";
import { TwoApiLogTable } from "./TwoApiLogTable";
import { TwoApiUsageChart } from "./TwoApiUsageChart";
import {
  bucketByMinute, groupIntoRequests, loadHiddenKeys, saveHiddenKeys, summarize,
} from "./twoapiLogModel";

type Phase = "stopped" | "starting" | "running" | "failed";

interface TwoApiStatus {
  phase: Phase;
  port: number;
  startedAtMs: number | null;
  lastError: string | null;
  account: string | null;
  modelCount: number;
  token: string;
  paused: boolean;
  pausedUntilMs: number | null;
  pauseReason: string | null;
  pauseCount: number;
  pauseMessage: string | null;
}

interface TwoApiCheck {
  id: string;
  label: string;
  ok: boolean;
  detail: string;
}

interface TwoApiReport {
  ok: boolean;
  checks: TwoApiCheck[];
  message: string;
}

interface RequestLogEntry {
  ts: string;
  source: string;
  message: string;
}

/** 与后端 twoapi::AUTOSTART_ID 一致：写进 config.auto_start_services */
const AUTOSTART_ID = "buddy2api";

export default function TwoApiPanel() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<TwoApiStatus | null>(null);
  const [report, setReport] = useState<TwoApiReport | null>(null);
  const [autoStart, setAutoStart] = useState(false);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const [copied, setCopied] = useState("");

  const refresh = useCallback(() => {
    invoke<TwoApiStatus>("buddy2api_status")
      .then(setStatus)
      .catch(() => setStatus(null));
  }, []);

  // 状态轮询：服务在跑时端口/账号/模型数会变（Buddy 切号后账号即时更新）。
  // 页面不可见时暂停，回到前台立即对齐（AUDIT-015）。
  useVisibleInterval(refresh, 2000);

  // ─── 请求日志 ───
  const [logs, setLogs] = useState<RequestLogEntry[]>([]);
  const [logView, setLogView] = useState<"table" | "stats">("table");

  const refreshLogs = useCallback(() => {
    invoke<RequestLogEntry[]>("buddy2api_request_logs")
      .then(setLogs)
      .catch((e) => { reportInvokeError(e, "src/components/buddy/TwoApiPanel.tsx:73"); });
  }, []);

  // 日志轮询（与状态轮询同频；请求日志是内存环形缓冲，轮询拿全量）。
  useVisibleInterval(refreshLogs, 2000);

  // 一次请求会拆成多行日志，归并成「一条请求一行」再交给表格/图表。
  const rows = useMemo(() => groupIntoRequests(logs), [logs]);
  // 「删除」是前端隐藏：键基于内容而非数组下标，轮询后仍稳定；会话内持久化。
  const [hidden, setHidden] = useState<Set<string>>(() => loadHiddenKeys());
  const visibleRows = useMemo(() => rows.filter((r) => !hidden.has(r.key)), [rows, hidden]);
  const summary = useMemo(() => summarize(visibleRows), [visibleRows]);
  const buckets = useMemo(() => bucketByMinute(visibleRows), [visibleRows]);

  const updateHidden = (next: Set<string>) => {
    setHidden(next);
    saveHiddenKeys(next);
  };
  const deleteLogRow = (key: string) => {
    if (hidden.has(key)) return;
    updateHidden(new Set([...hidden, key]));
  };

  const clearLogs = async () => {
    try {
      await invoke("buddy2api_clear_request_logs");
      setLogs([]);
      updateHidden(new Set());
    } catch (e) {
      setNotice(String(e));
    }
  };

  useEffect(() => {
    void invoke<string[]>("get_auto_start_services")
      .then((list) => setAutoStart((list || []).includes(AUTOSTART_ID)))
      .catch((e) => { reportInvokeError(e, "src/components/buddy/TwoApiPanel.tsx:100"); });
  }, []);

  const toggleAutoStart = async () => {
    const next = !autoStart;
    setAutoStart(next);
    try {
      await invoke("set_auto_start_service", { serviceId: AUTOSTART_ID, enabled: next });
    } catch (e) {
      setAutoStart(!next);
      setNotice(String(e));
    }
  };

  const [portInput, setPortInput] = useState("");

  // 状态里的端口是实际在用的（可能与配置不同：服务未启动时显示配置值）
  useEffect(() => {
    if (status?.port) setPortInput(String(status.port));
  }, [status?.port]);

  const savePort = async () => {
    const n = Number(portInput);
    if (!Number.isInteger(n) || n < 1024 || n > 65535) {
      setNotice(t("buddy.twoapi.badPort"));
      return;
    }
    setBusy(true);
    setNotice("");
    try {
      // 后端会：保存配置 → 同步 AI 模块里指向 2API 的供应商 URL → 若在跑则按新端口重启
      setStatus(await invoke<TwoApiStatus>("buddy2api_set_port", { port: n }));
      setNotice(t("buddy.twoapi.portSaved"));
    } catch (e) {
      setNotice(String(e));
    } finally {
      setBusy(false);
    }
  };

  const runPreflight = useCallback(async () => {
    setBusy(true);
    try {
      setReport(await invoke<TwoApiReport>("buddy2api_preflight"));
    } catch (e) {
      setNotice(String(e));
    } finally {
      setBusy(false);
    }
  }, []);

  const start = async () => {
    setBusy(true);
    setNotice("");
    try {
      setStatus(await invoke<TwoApiStatus>("buddy2api_start", { port: null }));
    } catch (e) {
      setNotice(String(e));
      setStatus(await invoke<TwoApiStatus>("buddy2api_status"));
    } finally {
      setBusy(false);
    }
  };

  const stop = async () => {
    setBusy(true);
    try {
      setStatus(await invoke<TwoApiStatus>("buddy2api_stop"));
    } catch (e) {
      setNotice(String(e));
    } finally {
      setBusy(false);
    }
  };

  // 一键停用：停止服务并关闭自动启动，确保不会随 Kira 再次拉起
  const disableAll = async () => {
    setBusy(true);
    setNotice("");
    try {
      await invoke("set_auto_start_service", { serviceId: AUTOSTART_ID, enabled: false });
      setAutoStart(false);
      setStatus(await invoke<TwoApiStatus>("buddy2api_stop"));
      setNotice(t("buddy.twoapi.disabledNotice"));
    } catch (e) {
      setNotice(String(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async (text: string, tag: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(tag);
      window.setTimeout(() => setCopied(""), 1500);
    } catch {
      setNotice(t("buddy.twoapi.copyFailed"));
    }
  };

  const running = status?.phase === "running";
  const paused = Boolean(status?.paused);
  const baseUrl = status ? "http://127.0.0.1:" + status.port : "http://127.0.0.1:8788";
  const pausedUntilText = status?.pausedUntilMs
    ? new Date(status.pausedUntilMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : "";

  return (
    <div className="flex min-h-0 flex-col gap-3 overflow-y-auto p-3 text-tiny">
      {/* ⓪ 风险提示 + 一键停用 */}
      <div className="flex items-start gap-2 p-2 rounded bg-amber-500/10 border border-amber-400/30 text-amber-100">
        <div className="flex-1 min-w-0">
          <div className="font-semibold">{t("buddy.twoapi.riskTitle")}</div>
          <div className="text-amber-200/80 leading-relaxed">{t("buddy.twoapi.riskWarning")}</div>
        </div>
        <button
          onClick={() => void disableAll()}
          disabled={busy}
          className="shrink-0 inline-flex items-center gap-1 px-2 py-1 rounded bg-rose-500/20 hover:bg-rose-500/30 border border-rose-400/30 text-rose-200 disabled:opacity-50"
        >
          <Power className="w-3 h-3" /> {t("buddy.twoapi.disableNow")}
        </button>
      </div>

      {/* ① 状态条 */}
      <div className="flex items-center gap-2 flex-wrap">
        <span
          className={
            "inline-flex items-center gap-1 px-2 py-0.5 rounded border " +
            (paused
              ? "border-amber-400/40 text-amber-300"
              : running
              ? "border-emerald-400/40 text-emerald-300"
              : status?.phase === "failed"
              ? "border-rose-400/40 text-rose-300"
              : "border-white/15 text-slate-400")
          }
        >
          <span className={"w-1.5 h-1.5 rounded-full " + (paused ? "bg-amber-400" : running ? "bg-emerald-400" : "bg-slate-500")} />
          {paused
            ? t("buddy.twoapi.paused")
            : running
            ? t("buddy.twoapi.running")
            : status?.phase === "failed"
            ? t("buddy.twoapi.failed")
            : t("buddy.twoapi.stopped")}
        </span>
        <span className="text-slate-400">
          {baseUrl} · {t("buddy.twoapi.account")}: {status?.account || "-"}
        </span>
        {status && status.modelCount > 0 && (
          <span className="text-slate-500">
            {t("buddy.twoapi.modelCount", { count: status.modelCount })}
          </span>
        )}
      </div>

      {paused && (
        <div className="flex flex-col gap-1 px-2 py-1.5 rounded bg-rose-500/15 border border-rose-400/40 text-rose-100">
          <div className="font-semibold">{t("buddy.twoapi.pausedTitle")}</div>
          <div className="break-words">{status?.pauseMessage || t("buddy.twoapi.paused")}</div>
          <div className="flex items-center gap-3 flex-wrap text-rose-200/80">
            {pausedUntilText && (
              <span>{t("buddy.twoapi.pausedUntil", { time: pausedUntilText })}</span>
            )}
            {status && status.pauseCount > 0 && (
              <span>{t("buddy.twoapi.pauseCount", { count: status.pauseCount })}</span>
            )}
          </div>
        </div>
      )}

      {status?.lastError && (
        <div className="px-2 py-1.5 rounded bg-rose-500/10 border border-rose-400/25 text-rose-200 break-words">
          {status.lastError}
        </div>
      )}
      {notice && (
        <div className="px-2 py-1.5 rounded bg-amber-500/10 border border-amber-400/25 text-amber-200 break-words">
          {notice}
        </div>
      )}

      {/* ② 控制 */}
      <div className="flex items-center gap-2 flex-wrap">
        {running ? (
          <button
            onClick={() => void stop()}
            disabled={busy}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white/10 hover:bg-white/15 disabled:opacity-50"
          >
            <Square className="w-3 h-3" /> {t("buddy.twoapi.stop")}
          </button>
        ) : (
          <button
            onClick={() => void start()}
            disabled={busy}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-[var(--module-accent)] text-white disabled:opacity-50"
          >
            <Play className="w-3 h-3" /> {t("buddy.twoapi.start")}
          </button>
        )}
        <button
          onClick={() => void runPreflight()}
          disabled={busy}
          className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-white/10 hover:bg-white/15 disabled:opacity-50"
        >
          <RefreshCw className="w-3 h-3" /> {t("buddy.twoapi.preflight")}
        </button>
        <label className="inline-flex items-center gap-1.5 cursor-pointer text-slate-300">
          <input type="checkbox" checked={autoStart} onChange={() => void toggleAutoStart()} />
          {t("buddy.twoapi.autoStart")}
        </label>
        <span className="inline-flex items-center gap-1">
          <span className="text-slate-400">{t("buddy.twoapi.port")}</span>
          <input
            value={portInput}
            onChange={(e) => setPortInput(e.target.value.replace(/[^0-9]/g, ""))}
            onKeyDown={(e) => {
              if (e.key === "Enter") void savePort();
            }}
            className="w-20 px-1.5 py-0.5 rounded bg-black/40 border border-white/15 text-slate-200 outline-none focus:border-[var(--module-accent)]/50"
          />
          <button
            onClick={() => void savePort()}
            disabled={busy}
            className="px-2 py-0.5 rounded bg-white/10 hover:bg-white/15 disabled:opacity-50"
          >
            {t("buddy.twoapi.savePort")}
          </button>
        </span>
      </div>

      {/* ③ 自检结果 */}
      {report && (
        <div className="flex flex-col gap-1 p-2 rounded bg-black/20 border border-white/8">
          {report.checks.map((c) => (
            <div key={c.id} className="flex items-start gap-2">
              <span
                className={
                  "mt-0.5 inline-flex items-center justify-center w-3.5 h-3.5 rounded " +
                  (c.ok ? "bg-emerald-500/20 text-emerald-300" : "bg-rose-500/20 text-rose-300")
                }
              >
                {c.ok ? <Check className="w-2.5 h-2.5" /> : <span className="text-[9px]">!</span>}
              </span>
              <span className="text-slate-200">{c.label}</span>
              <span className="text-slate-500 break-words">{c.detail}</span>
            </div>
          ))}
        </div>
      )}

      {/* ④ 客户端接入 */}
      <div className="flex flex-col gap-1.5 p-2 rounded bg-black/20 border border-white/8">
        <div className="flex items-center gap-2">
          <span className="text-slate-400">{t("buddy.twoapi.baseUrl")}</span>
          <code className="text-slate-200">{baseUrl}</code>
          <button
            onClick={() => void copy(baseUrl, "url")}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/10 hover:bg-white/15"
          >
            {copied === "url" ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
          </button>
        </div>
        <div className="flex items-start gap-2 min-w-0">
          <span className="shrink-0 text-slate-400">{t("buddy.twoapi.token")}</span>
          <code className="min-w-0 flex-1 break-all select-all text-slate-200">
            {status?.token || "-"}
          </code>
          <button
            onClick={() => status?.token && void copy(status.token, "token")}
            disabled={!status?.token}
            className="shrink-0 inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/10 hover:bg-white/15 disabled:opacity-50"
          >
            {copied === "token" ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
          </button>
        </div>
        <div className="text-slate-500">{t("buddy.twoapi.tokenHint")}</div>
        <div className="text-slate-500">{t("buddy.twoapi.endpoints")}</div>
        <div className="flex flex-wrap gap-1">
          {["/v1/chat/completions", "/v1/messages", "/v1/responses", "/v1/models"].map((p) => (
            <code key={p} className="px-1.5 py-0.5 rounded bg-white/5 text-slate-300">
              {p}
            </code>
          ))}
        </div>
      </div>

      {/* ⑤ 请求日志（2API 服务转发的请求，可清空） */}
      <div className="flex flex-col rounded bg-black/20 border border-white/8">
        <div className="flex items-center gap-2 px-2 py-1.5 border-b border-white/8">
          <span className="text-slate-300 font-semibold">{t("buddy.twoapi.requestLog")}</span>
          <span className="text-slate-600 tabular-nums">({visibleRows.length})</span>
          <div className="flex items-center gap-0.5 rounded-ctl bg-white/5 p-0.5">
            {(["table", "stats"] as const).map((view) => (
              <button
                key={view}
                onClick={() => setLogView(view)}
                className={`cursor-pointer rounded px-1.5 py-0.5 text-micro transition ${
                  logView === view
                    ? "bg-[var(--module-accent)] text-white"
                    : "text-slate-400 hover:text-slate-100"
                }`}
              >
                {t(view === "table" ? "buddy.twoapi.logTab" : "buddy.twoapi.statsTab")}
              </button>
            ))}
          </div>
          <div className="flex-1" />
          <button
            onClick={() => void refreshLogs()}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/5 hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer transition"
            title={t("buddy.refresh")}
          >
            <RefreshCw className="w-3 h-3" />
          </button>
          <button
            onClick={() => void clearLogs()}
            disabled={logs.length === 0}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/5 hover:bg-white/10 text-slate-400 hover:text-rose-300 cursor-pointer transition disabled:opacity-40 disabled:cursor-not-allowed"
            title={t("buddy.twoapi.clearLogs")}
          >
            <Trash2 className="w-3 h-3" /> {t("buddy.twoapi.clearLogs")}
          </button>
        </div>
        {logView === "table" ? (
          <TwoApiLogTable
            rows={visibleRows}
            hiddenCount={hidden.size}
            onDeleteRow={deleteLogRow}
            onRestoreHidden={() => updateHidden(new Set())}
          />
        ) : (
          <TwoApiUsageChart summary={summary} buckets={buckets} />
        )}
      </div>

      {/* 说明 */}
      <div className="text-slate-500 leading-relaxed">{t("buddy.twoapi.hint")}</div>
    </div>
  );
}
