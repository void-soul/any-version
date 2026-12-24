import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { RefreshCw, Square, Video } from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

interface RtspConfig {
  port: number;
  pathName: string;
  sourceType: string;
  cameraName?: string;
  filePath?: string;
}

interface RtspServerStatus {
  id: string;
  running: boolean;
  localUrl?: string | null;
  lanUrl?: string | null;
  lastError?: string | null;
  uptimeSeconds: number;
  config?: RtspConfig | null;
}

function formatUptime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${total % 60}s`;
  return `${total}s`;
}

/** RTSP 服务小组件：显示运行中的推流实例，支持单个/全部停止。 */
export default function RtspServerWidget() {
  const { t } = useTranslation();
  const [servers, setServers] = useState<RtspServerStatus[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);

  const refresh = useCallback(() => {
    invoke<RtspServerStatus[]>("get_all_rtsp_server_statuses")
      .then((list) => {
        setServers(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.rtspServer.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 4000);

  const stopServer = (id: string) => {
    if (busyId) return;
    setBusyId(id);
    invoke("stop_rtsp_server", { id })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.rtspServer.stop",
          notify: true,
          message: t("desktop.rtspServer.stopFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const stopAll = () => {
    if (busyId) return;
    setBusyId("*");
    invoke("stop_all_rtsp_servers")
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.rtspServer.stopAll",
          notify: true,
          message: t("desktop.rtspServer.stopFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const titleOf = (server: RtspServerStatus) => {
    const config = server.config;
    if (!config) return server.id;
    return config.cameraName || config.filePath || config.pathName || server.id;
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.rtspServer.active", { count: servers.length })}
        </span>
        {servers.length > 1 && (
          <button
            type="button"
            disabled={busyId !== null}
            onClick={stopAll}
            className="rounded-ctl px-1.5 h-6 text-tiny text-rose-300 hover:bg-rose-500/15 disabled:opacity-40"
          >
            {t("desktop.rtspServer.stopAll")}
          </button>
        )}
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
        {error && servers.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.rtspServer.loadFailed")}
          </div>
        ) : loading && servers.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : servers.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Video className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.rtspServer.empty")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely(
                  "rtspServer",
                  "desktop.rtspServer.open",
                  t("desktop.openModuleFailed"),
                )
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.rtspServer.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {servers.map((server) => (
              <div data-ctx-row key={server.id} className="rounded-ctl bg-white/[0.03] px-2 py-1.5">
                <div className="flex items-center gap-1.5">
                  <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400" />
                  <span className="min-w-0 flex-1 truncate text-caption text-slate-200" title={titleOf(server)}>
                    {titleOf(server)}
                  </span>
                  <span className="shrink-0 text-micro tabular-nums text-slate-500">
                    {formatUptime(server.uptimeSeconds)}
                  </span>
                  <button
                    type="button"
                    disabled={busyId !== null}
                    title={t("desktop.rtspServer.stop")}
                    aria-label={t("desktop.rtspServer.stop")}
                    onClick={() => stopServer(server.id)}
                    className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-rose-300 hover:bg-rose-500/20 disabled:opacity-40"
                  >
                    <Square className="h-3 w-3" />
                  </button>
                </div>
                <div className="mt-0.5 truncate font-mono text-micro text-slate-500" title={server.lanUrl || server.localUrl || ""}>
                  {server.lanUrl || server.localUrl || `:${server.config?.port ?? ""}/${server.config?.pathName ?? ""}`}
                </div>
                {server.lastError && (
                  <div className="mt-0.5 truncate text-micro text-rose-300" title={server.lastError}>
                    {server.lastError}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
