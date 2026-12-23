import { useCallback, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Monitor, RefreshCw, Search, Terminal } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

interface RdpConnection {
  id: string;
  name: string;
  host: string;
  port: number;
  kind: string;
  username: string;
  note: string;
  group: string;
}

/** 远程连接小组件：按分组/关键字筛选连接并一键发起远程桌面。 */
export default function RdpWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const [connections, setConnections] = useState<RdpConnection[]>([]);
  const [folders, setFolders] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);

  const savedGroup = typeof widget.config.group === "string" ? widget.config.group : "";

  const refresh = useCallback(() => {
    Promise.all([
      invoke<RdpConnection[]>("rdp_list"),
      invoke<string[]>("rdp_groups_list"),
    ])
      .then(([nextConnections, nextFolders]) => {
        setConnections(nextConnections);
        setFolders(nextFolders);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.rdp.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 30000);

  const groupOptions = useMemo(() => {
    const set = new Set<string>(folders);
    for (const conn of connections) if (conn.group) set.add(conn.group);
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [connections, folders]);

  const changeGroup = (next: string) => {
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, group: next })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.rdp.saveGroup",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  const filtered = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    return connections
      .filter((conn) => {
        if (savedGroup && conn.group !== savedGroup) return false;
        if (!keyword) return true;
        return [conn.name, conn.host, conn.username, conn.note, conn.group].some((text) =>
          text.toLowerCase().includes(keyword),
        );
      })
      .sort((a, b) => a.group.localeCompare(b.group) || a.name.localeCompare(b.name));
  }, [connections, query, savedGroup]);

  const launch = (conn: RdpConnection) => {
    if (busyId) return;
    if (conn.kind === "ssh") {
      openModuleSafely("rdp", "desktop.rdp.open", t("desktop.openModuleFailed"));
      return;
    }
    setBusyId(conn.id);
    invoke<string | null>("rdp_launch", { id: conn.id })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.rdp.launch",
          notify: true,
          message: t("desktop.rdp.launchFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 pt-1.5">
        <div className="relative min-w-0 flex-1">
          <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder={t("desktop.rdp.searchPlaceholder")}
            className="ui-input h-7 w-full pl-7 pr-2 text-tiny"
          />
        </div>
        <select
          aria-label={t("desktop.rdp.group")}
          value={savedGroup}
          onChange={(event) => changeGroup(event.target.value)}
          className="ui-input h-7 max-w-[34%] px-1.5 text-tiny"
        >
          <option value="">{t("desktop.rdp.allGroups")}</option>
          {groupOptions.map((group) => (
            <option key={group} value={group}>
              {group}
            </option>
          ))}
        </select>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={refresh}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && connections.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.rdp.loadFailed")}
          </div>
        ) : loading && connections.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : connections.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Monitor className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.rdp.empty")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely("rdp", "desktop.rdp.open", t("desktop.openModuleFailed"))
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.rdp.open")}
            </button>
          </div>
        ) : filtered.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.rdp.noMatch")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {filtered.map((conn) => (
              <button
                key={conn.id}
                type="button"
                disabled={busyId === conn.id}
                onClick={() => launch(conn)}
                title={`${conn.host}:${conn.port}`}
                className="flex w-full items-center gap-2 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5 disabled:opacity-50"
              >
                <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-white/5 text-slate-300">
                  {conn.kind === "ssh" ? (
                    <Terminal className="h-3.5 w-3.5" />
                  ) : (
                    <Monitor className="h-3.5 w-3.5" />
                  )}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center gap-1.5">
                    <span className="min-w-0 flex-1 truncate text-caption text-slate-200">
                      {conn.name}
                    </span>
                    <span className="shrink-0 rounded bg-white/5 px-1 text-micro uppercase text-slate-400">
                      {conn.kind}
                    </span>
                  </span>
                  <span className="block truncate text-micro text-slate-500">
                    {conn.username ? `${conn.username}@` : ""}
                    {conn.host}:{conn.port}
                    {conn.group ? ` · ${conn.group}` : ""}
                  </span>
                </span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
