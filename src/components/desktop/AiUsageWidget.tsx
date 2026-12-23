import { useCallback, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Play, RefreshCw, Square } from "lucide-react";
import type { AggregateStatus } from "../../contracts/ai";
import { formatNumber } from "../../utils/format";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

interface UsageSummary {
  total_records: number;
  total_input_tokens: number;
  total_output_tokens: number;
  total_tokens: number;
  total_success: number;
  total_failure: number;
  by_tool: {
    tool_id: string;
    request_count: number;
    total_tokens: number;
  }[];
}

/** AI 小组件：展示用量统计与聚合服务状态，可启停聚合服务。 */
export default function AiUsageWidget() {
  const { t } = useTranslation();
  const [summary, setSummary] = useState<UsageSummary | null>(null);
  const [aggregate, setAggregate] = useState<AggregateStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(() => {
    Promise.all([
      invoke<UsageSummary>("get_usage_summary"),
      invoke<AggregateStatus>("get_aggregate_status"),
    ])
      .then(([nextSummary, nextAggregate]) => {
        setSummary(nextSummary);
        setAggregate(nextAggregate);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.aiUsage.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 15000);

  const toggleAggregate = () => {
    if (busy || !aggregate) return;
    setBusy(true);
    const command = aggregate.running ? "stop_aggregate_service" : "start_aggregate_service";
    invoke(command)
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.aiUsage.${command}`,
          notify: true,
          message: aggregate.running
            ? t("desktop.aiUsage.stopFailed")
            : t("desktop.aiUsage.startFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const topTools = useMemo(() => {
    const rows = [...(summary?.by_tool ?? [])];
    rows.sort((a, b) => b.total_tokens - a.total_tokens || b.request_count - a.request_count);
    return rows.slice(0, 4);
  }, [summary]);

  const attempts = (summary?.total_success ?? 0) + (summary?.total_failure ?? 0);
  const successRate = attempts > 0 ? Math.round(((summary?.total_success ?? 0) / attempts) * 100) : null;

  if (error && !summary) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 text-caption text-slate-400">
        <span>{t("desktop.aiUsage.loadFailed")}</span>
        <button type="button" onClick={refresh} className="ui-btn h-6 px-2 text-tiny">
          {t("desktop.refresh")}
        </button>
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className="text-tiny text-slate-400">{t("desktop.aiUsage.usage")}</span>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={refresh}
          className="ml-auto flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={() =>
            openModuleSafely("ai", "desktop.aiUsage.open", t("desktop.openModuleFailed"))
          }
          className="rounded-ctl px-1.5 h-6 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          {t("desktop.aiUsage.open")}
        </button>
      </div>

      <div className="grid shrink-0 grid-cols-3 gap-1.5">
        <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
          <div className="text-micro text-slate-500">{t("desktop.aiUsage.requests")}</div>
          <div className="text-caption font-semibold tabular-nums text-slate-100">
            {summary ? formatNumber(summary.total_records) : "–"}
          </div>
        </div>
        <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
          <div className="text-micro text-slate-500">{t("desktop.aiUsage.tokens")}</div>
          <div className="truncate text-caption font-semibold tabular-nums text-slate-100">
            {summary ? formatNumber(summary.total_tokens) : "–"}
          </div>
        </div>
        <div className="rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
          <div className="text-micro text-slate-500">{t("desktop.aiUsage.successRate")}</div>
          <div className="text-caption font-semibold tabular-nums text-slate-100">
            {successRate === null ? "–" : `${successRate}%`}
          </div>
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-2 rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
        <span
          className={`h-2 w-2 shrink-0 rounded-full ${
            aggregate?.running ? "bg-emerald-400" : "bg-slate-500"
          }`}
        />
        <div className="min-w-0 flex-1">
          <div className="text-caption text-slate-200">
            {t("desktop.aiUsage.aggregate")}{" "}
            <span className="text-tiny text-slate-400">
              {aggregate?.running
                ? t("desktop.aiUsage.running")
                : t("desktop.aiUsage.stopped")}
            </span>
            {aggregate?.running && aggregate.port > 0 ? (
              <span className="ml-1 text-tiny tabular-nums text-slate-500">:{aggregate.port}</span>
            ) : null}
          </div>
          {aggregate && (
            <div className="truncate text-micro text-slate-500">
              {t("desktop.aiUsage.candidates", { count: aggregate.candidateCount })}
              {aggregate.detail ? ` · ${aggregate.detail}` : ""}
            </div>
          )}
        </div>
        <button
          type="button"
          disabled={busy || loading || !aggregate}
          onClick={toggleAggregate}
          className={`flex h-6 shrink-0 items-center gap-1 rounded-ctl px-2 text-tiny transition-colors disabled:opacity-40 ${
            aggregate?.running
              ? "bg-rose-500/15 text-rose-300 hover:bg-rose-500/25"
              : "bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25"
          }`}
        >
          {aggregate?.running ? <Square className="h-3 w-3" /> : <Play className="h-3 w-3" />}
          {aggregate?.running ? t("desktop.aiUsage.stop") : t("desktop.aiUsage.start")}
        </button>
      </div>

      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {topTools.length === 0 ? (
          <div className="flex h-full items-center justify-center text-tiny text-slate-500">
            {t("desktop.aiUsage.noTools")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            <div className="px-1.5 text-micro font-semibold uppercase tracking-wide text-slate-500">
              {t("desktop.aiUsage.byTool")}
            </div>
            {topTools.map((tool) => (
              <div key={tool.tool_id} className="flex items-center gap-2 rounded-ctl px-1.5 py-0.5">
                <span className="min-w-0 flex-1 truncate text-tiny text-slate-300" title={tool.tool_id}>
                  {tool.tool_id}
                </span>
                <span className="shrink-0 text-micro tabular-nums text-slate-500">
                  {formatNumber(tool.request_count)} · {formatNumber(tool.total_tokens)}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
