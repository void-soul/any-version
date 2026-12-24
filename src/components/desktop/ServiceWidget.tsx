import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Boxes, Play, RefreshCw, Square } from "lucide-react";
import type { NodeProjectDef, NodeProjectStatus } from "../node/NodeManagerPanel.model";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

const STATUS_DOT: Record<string, string> = {
  running: "bg-emerald-400",
  stopped: "bg-slate-500",
  port_conflict: "bg-amber-400",
  not_installed: "bg-slate-600",
};

const STATUS_LABEL_KEY: Record<string, string> = {
  running: "desktop.service.running",
  stopped: "desktop.service.stopped",
  port_conflict: "desktop.service.portConflict",
  not_installed: "desktop.service.notInstalled",
};

/** 服务小组件：展示本地托管服务运行状态，支持一键启动/停止。 */
export default function ServiceWidget() {
  const { t } = useTranslation();
  const [statuses, setStatuses] = useState<NodeProjectStatus[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);

  const refresh = useCallback(() => {
    invoke<NodeProjectDef[]>("npm_list_projects")
      .then((projects) =>
        Promise.all(
          projects.map((project) =>
            invoke<NodeProjectStatus>("npm_status", { projectId: project.id }).catch((err) => {
              reportInvokeError(err, "desktop.service.status");
              return null;
            }),
          ),
        ),
      )
      .then((rows) => {
        setStatuses(rows.filter((row): row is NodeProjectStatus => row !== null));
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.service.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 6000);

  const runAction = (status: NodeProjectStatus) => {
    if (busyId) return;
    const command = status.status === "running" ? "npm_stop" : "npm_start";
    setBusyId(status.id);
    invoke(command, { projectId: status.id })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.service.${command}`,
          notify: true,
          message: t("desktop.service.actionFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const runningCount = statuses.filter((status) => status.status === "running").length;
  const openService = () =>
    openModuleSafely("node", "desktop.service.open", t("desktop.openModuleFailed"));

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.service.summary", { running: runningCount, total: statuses.length })}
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
        {error && statuses.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.service.loadFailed")}
          </div>
        ) : loading && statuses.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : statuses.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Boxes className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.service.empty")}</div>
            <button type="button" onClick={openService} className="ui-btn h-7 px-2.5 text-tiny">
              {t("desktop.service.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {statuses.map((status) => {
              const running = status.status === "running";
              const actionable = running || status.status === "stopped";
              const conflict =
                status.status === "port_conflict" && status.conflictProcess
                  ? ` (${status.conflictProcess})`
                  : "";
              return (
                <div data-ctx-row
                  key={status.id}
                  className="flex items-center gap-2 rounded-ctl px-1.5 py-1 transition-colors hover:bg-white/5"
                >
                  <span
                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                      STATUS_DOT[status.status] ?? "bg-slate-500"
                    }`}
                  />
                  <button
                    type="button"
                    onClick={openService}
                    className="min-w-0 flex-1 text-left"
                    title={status.error || status.displayName}
                  >
                    <span className="block truncate text-caption text-slate-200">
                      {status.displayName}
                    </span>
                    <span className="block truncate text-micro text-slate-500">
                      {t(STATUS_LABEL_KEY[status.status] ?? "desktop.service.stopped")}
                      {status.port ? ` · :${status.port}` : ""}
                      {conflict}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={busyId !== null || !actionable}
                    title={
                      running
                        ? t("desktop.service.stop")
                        : actionable
                          ? t("desktop.service.start")
                          : t("desktop.service.open")
                    }
                    aria-label={running ? t("desktop.service.stop") : t("desktop.service.start")}
                    onClick={() => (actionable ? runAction(status) : openService())}
                    className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl transition-colors disabled:opacity-35 ${
                      running
                        ? "text-rose-300 hover:bg-rose-500/20"
                        : "text-emerald-300 hover:bg-emerald-500/20"
                    }`}
                  >
                    {running ? <Square className="h-3 w-3" /> : <Play className="h-3 w-3" />}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
