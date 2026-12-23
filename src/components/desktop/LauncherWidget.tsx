import { useCallback, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import {
  Box,
  Folder,
  Globe,
  Layers,
  RefreshCw,
  Rocket,
  Search,
  Terminal,
} from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import type { Item } from "../launcher/types";

const MAX_RESULTS = 40;

function iconForType(itemType: number) {
  switch (itemType) {
    case 1:
      return Folder;
    case 2:
      return Globe;
    case 3:
      return Terminal;
    case 4:
      return Box;
    case 5:
      return Layers;
    default:
      return Rocket;
  }
}

/** 启动器小组件：按最近使用排序的快捷启动列表，支持搜索并直接执行。 */
export default function LauncherWidget() {
  const { t } = useTranslation();
  const [items, setItems] = useState<Item[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<number | null>(null);

  const refresh = useCallback(() => {
    invoke<Item[]>("launcher_get_all_items")
      .then((list) => {
        setItems(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.launcher.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 30000);

  const filtered = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    const sorted = [...items].sort(
      (a, b) =>
        (b.data.lastOpen ?? 0) - (a.data.lastOpen ?? 0) ||
        (b.data.openNumber ?? 0) - (a.data.openNumber ?? 0) ||
        a.order - b.order ||
        a.name.localeCompare(b.name),
    );
    const matched = keyword
      ? sorted.filter((item) =>
          [item.name, item.data.remark ?? "", item.data.target ?? ""].some((text) =>
            text.toLowerCase().includes(keyword),
          ),
        )
      : sorted;
    return matched.slice(0, MAX_RESULTS);
  }, [items, query]);

  const launch = (item: Item) => {
    if (busyId !== null) return;
    setBusyId(item.id);
    invoke("launcher_execute_item", { itemId: item.id > 0 ? item.id : null, item })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.launcher.execute",
          notify: true,
          message: t("desktop.launcher.launchFailed"),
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
            placeholder={t("desktop.launcher.searchPlaceholder")}
            className="ui-input h-7 w-full pl-7 pr-2 text-tiny"
          />
        </div>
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
        {error && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.launcher.loadFailed")}
          </div>
        ) : loading && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.launcher.empty")}
          </div>
        ) : filtered.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.launcher.noMatch")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {filtered.map((item) => {
              const Icon = iconForType(item.itemType);
              const subtitle = item.data.remark || item.data.target || "";
              return (
                <button
                  key={item.id}
                  type="button"
                  disabled={busyId === item.id}
                  onClick={() => launch(item)}
                  title={subtitle || item.name}
                  className="flex w-full items-center gap-2 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5 disabled:opacity-50"
                >
                  <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-white/5 text-slate-300">
                    <Icon className="h-3.5 w-3.5" />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-caption text-slate-200">{item.name}</span>
                    {subtitle && (
                      <span className="block truncate text-micro text-slate-500">{subtitle}</span>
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
