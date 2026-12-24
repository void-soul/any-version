import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy, ExternalLink, RefreshCw, Server, Square } from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { copyTextSafely, openModuleSafely } from "./widgetUtils";

interface RunningServer {
  port: number;
  path: string;
}

/** HTTP 服务小组件：列出运行中的静态文件服务，支持复制/打开地址与停止。 */
export default function HttpServerWidget() {
  const { t } = useTranslation();
  const [servers, setServers] = useState<RunningServer[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyPort, setBusyPort] = useState<number | null>(null);
  const [copiedPort, setCopiedPort] = useState<number | null>(null);

  const refresh = useCallback(() => {
    invoke<RunningServer[]>("get_running_http_servers")
      .then((list) => {
        setServers(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.httpServer.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 5000);

  const stopServer = (port: number) => {
    if (busyPort !== null) return;
    setBusyPort(port);
    invoke("stop_http_server", { port })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.httpServer.stop",
          notify: true,
          message: t("desktop.httpServer.stopFailed"),
        }),
      )
      .finally(() => setBusyPort(null));
  };

  const copyAddress = (port: number) => {
    const url = `http://127.0.0.1:${port}`;
    copyTextSafely(url)
      .then(() => {
        setCopiedPort(port);
        window.setTimeout(() => setCopiedPort((cur) => (cur === port ? null : cur)), 1400);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.httpServer.copy",
          notify: true,
          message: t("desktop.httpServer.copyFailed"),
        }),
      );
  };

  const openInBrowser = (port: number) => {
    openUrl(`http://127.0.0.1:${port}`).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.httpServer.openUrl",
        notify: true,
        message: t("desktop.httpServer.openFailed"),
      }),
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.httpServer.running", { count: servers.length })}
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
        {error && servers.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.httpServer.loadFailed")}
          </div>
        ) : loading && servers.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : servers.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Server className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.httpServer.empty")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely(
                  "httpServer",
                  "desktop.httpServer.open",
                  t("desktop.openModuleFailed"),
                )
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.httpServer.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {servers.map((server) => (
              <div data-ctx-row key={server.port} className="rounded-ctl bg-white/[0.03] px-2 py-1.5">
                <div className="flex items-center gap-1.5">
                  <span className="font-mono text-caption font-semibold tabular-nums text-slate-100">
                    :{server.port}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-tiny text-slate-400" title={server.path}>
                    {server.path}
                  </span>
                  <button
                    type="button"
                    title={t("desktop.httpServer.copyUrl")}
                    aria-label={t("desktop.httpServer.copyUrl")}
                    onClick={() => copyAddress(server.port)}
                    className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
                  >
                    {copiedPort === server.port ? (
                      <Check className="h-3 w-3 text-emerald-400" />
                    ) : (
                      <Copy className="h-3 w-3" />
                    )}
                  </button>
                  <button
                    type="button"
                    title={t("desktop.httpServer.browse")}
                    aria-label={t("desktop.httpServer.browse")}
                    onClick={() => openInBrowser(server.port)}
                    className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
                  >
                    <ExternalLink className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    disabled={busyPort === server.port}
                    title={t("desktop.httpServer.stop")}
                    aria-label={t("desktop.httpServer.stop")}
                    onClick={() => stopServer(server.port)}
                    className="flex h-6 w-6 items-center justify-center rounded-ctl text-rose-300 hover:bg-rose-500/20 disabled:opacity-40"
                  >
                    <Square className="h-3 w-3" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
