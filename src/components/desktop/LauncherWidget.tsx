import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import {
  Box,
  ChevronDown,
  ChevronRight,
  FileText,
  Folder,
  Globe,
  Layers,
  Loader2,
  RefreshCw,
  Rocket,
  Search,
  Terminal,
} from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { looksLikeUrl, normalizeUrl } from "../launcher/LauncherPanel.model";
import type { Classification, FileHit, Item } from "../launcher/types";
import { desktopApi, type WidgetProps } from "./desktopApi";
import {
  buildClassificationMap,
  buildFileSearchOptions,
  classificationPath,
  filterItemsByQuery,
  groupItemsByCategory,
  itemSubPath,
  readCollapsedGroups,
  toggleCollapsedGroup,
  visibleGroupItems,
} from "./launcherSearch";

const MAX_RESULTS = 40;
/** 本机文件搜索防抖（毫秒）。 */
const FILE_SEARCH_DEBOUNCE = 250;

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

/**
 * 启动器小组件：
 * - 平时按**顶级类目**分组展示，组标题可折叠（折叠状态记在组件 config 里）；
 * - 搜索是启动模块的**高级搜索**：拼音首字母 / 备注 / 目标路径都能命中，
 *   并额外搜索本机文件、识别可直接打开的网址；搜索结果切扁平列表并标注类目。
 */
export default function LauncherWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const [items, setItems] = useState<Item[]>([]);
  const [classifications, setClassifications] = useState<Classification[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<number | null>(null);
  const [collapsed, setCollapsed] = useState<string[]>(() =>
    readCollapsedGroups(widget.config),
  );
  // 本次会话里点过「显示其余」的分组
  const [expandedGroups, setExpandedGroups] = useState<string[]>([]);
  const [fileHits, setFileHits] = useState<FileHit[]>([]);
  const [fileSearchBusy, setFileSearchBusy] = useState(false);
  const [fileSearchError, setFileSearchError] = useState("");
  const fileReqRef = useRef(0);

  const refresh = useCallback(() => {
    Promise.all([
      invoke<Item[]>("launcher_get_all_items"),
      invoke<Classification[]>("launcher_get_classifications"),
    ])
      .then(([nextItems, nextClassifications]) => {
        setItems(nextItems);
        setClassifications(nextClassifications);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.launcher.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 30000);

  const classificationMap = useMemo(
    () => buildClassificationMap(classifications),
    [classifications],
  );

  const keyword = query.trim();

  const groups = useMemo(
    () => groupItemsByCategory(items, classificationMap),
    [items, classificationMap],
  );

  const matchedItems = useMemo(
    () => filterItemsByQuery(items, keyword, classificationMap).slice(0, MAX_RESULTS),
    [items, keyword, classificationMap],
  );

  // 本机文件搜索：250ms 防抖 + 请求代次校验，避免过期结果盖掉新结果。
  useEffect(() => {
    const q = keyword;
    if (!q) {
      fileReqRef.current++;
      setFileHits([]);
      setFileSearchBusy(false);
      setFileSearchError("");
      return;
    }
    const req = ++fileReqRef.current;
    setFileSearchError("");
    setFileSearchBusy(true);
    const timer = window.setTimeout(() => {
      invoke<FileHit[]>("file_search_query", buildFileSearchOptions(q))
        .then((list) => {
          if (fileReqRef.current !== req) return;
          setFileHits(list);
          setFileSearchBusy(false);
        })
        .catch((err) => {
          if (fileReqRef.current !== req) return;
          setFileHits([]);
          setFileSearchBusy(false);
          setFileSearchError(String(err));
        });
    }, FILE_SEARCH_DEBOUNCE);
    return () => {
      window.clearTimeout(timer);
      fileReqRef.current++;
    };
  }, [keyword]);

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

  const openFileHit = (hit: FileHit) => {
    invoke("launcher_execute_raw", {
      file: hit.path,
      params: null,
      runAsAdmin: false,
      startLocation: null,
    }).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.launcher.openFile",
        notify: true,
        message: t("desktop.launcher.launchFailed"),
      }),
    );
  };

  const openUrlDirect = (url: string) => {
    openUrl(url).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.launcher.openUrl",
        notify: true,
        message: t("desktop.launcher.launchFailed"),
      }),
    );
  };

  const toggleGroup = (key: string) => {
    const next = toggleCollapsedGroup(collapsed, key);
    setCollapsed(next);
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, collapsedGroups: next })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.launcher.saveCollapse",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  const renderItemButton = (item: Item, categoryLabel?: string) => {
    const Icon = iconForType(item.itemType);
    const subPath = itemSubPath(item, classificationMap);
    // 搜索态标注**完整**类目路径（顶级类目也在内），浏览态只显示子类目（顶级类目已经是组标题）。
    const subtitle =
      categoryLabel ??
      (subPath.length ? subPath.join(" / ") : item.data.remark || item.data.target || "");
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
          {item.data.icon ? (
            <img src={item.data.icon} className="h-4 w-4 object-contain" alt="" />
          ) : (
            <Icon className="h-3.5 w-3.5" />
          )}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-caption text-slate-200">{item.name}</span>
          {subtitle && (
            <span className="block truncate text-micro text-slate-500">{subtitle}</span>
          )}
        </span>
      </button>
    );
  };

  const urlCandidate = keyword && looksLikeUrl(keyword) ? normalizeUrl(keyword) : "";
  const searching = Boolean(keyword);

  /** 回车打开第一条结果；顺序与列表展示一致。文件结果还在查询时可能是旧的，不能打开。 */
  const openFirstResult = () => {
    if (urlCandidate) openUrlDirect(urlCandidate);
    else if (matchedItems[0]) launch(matchedItems[0]);
    else if (!fileSearchBusy && fileHits[0]) openFileHit(fileHits[0]);
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 pt-1.5">
        <div className="relative min-w-0 flex-1">
          <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return; // 输入法选词的回车
              if (event.key === "Enter") openFirstResult();
              else if (event.key === "Escape") setQuery("");
            }}
            placeholder={t("desktop.launcher.searchPlaceholder")}
            title={t("desktop.launcher.advancedSearchHint")}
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
        ) : searching ? (
          /* 搜索态：扁平结果，标注类目 */
          <div className="flex flex-col gap-0.5">
            {urlCandidate && (
              <button
                type="button"
                onClick={() => openUrlDirect(urlCandidate)}
                title={t("desktop.launcher.openUrl")}
                className="flex w-full items-center gap-2 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5"
              >
                <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-white/5 text-slate-300">
                  <Globe className="h-3.5 w-3.5" />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-caption text-slate-200">
                    {urlCandidate}
                  </span>
                  <span className="block truncate text-micro text-slate-500">
                    {t("desktop.launcher.openUrl")}
                  </span>
                </span>
              </button>
            )}
            {matchedItems.length === 0 && !urlCandidate && !fileSearchBusy ? (
              <div className="py-4 text-center text-caption text-slate-500">
                {t("desktop.launcher.noMatch")}
              </div>
            ) : (
              matchedItems.map((item) => {
                const path = classificationPath(item.classificationId, classificationMap);
                return renderItemButton(
                  item,
                  path.length ? path.join(" / ") : t("desktop.launcher.categoryUncategorized"),
                );
              })
            )}
            {fileSearchBusy && (
              <div className="flex items-center justify-center gap-1.5 py-2 text-micro text-slate-500">
                <Loader2 className="h-3 w-3 animate-spin" />
                {t("desktop.launcher.fileSearching")}
              </div>
            )}
            {fileSearchError && (
              <div className="py-1 text-center text-micro text-rose-400">
                {t("desktop.launcher.fileSearchFailed")}
              </div>
            )}
            {fileHits.length > 0 && (
              <>
                <div className="mt-1 px-1.5 text-micro font-semibold uppercase tracking-wide text-slate-500">
                  {t("desktop.launcher.fileResults")}
                </div>
                {fileHits.map((hit) => (
                  <button
                    key={hit.path}
                    type="button"
                    onClick={() => openFileHit(hit)}
                    title={hit.path}
                    className="flex w-full items-center gap-2 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5"
                  >
                    <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-white/5 text-slate-300">
                      {hit.isDir ? (
                        <Folder className="h-3.5 w-3.5" />
                      ) : (
                        <FileText className="h-3.5 w-3.5" />
                      )}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-caption text-slate-200">
                        {hit.name}
                      </span>
                      <span className="block truncate text-micro text-slate-500">
                        {hit.path}
                      </span>
                    </span>
                  </button>
                ))}
              </>
            )}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.launcher.empty")}
          </div>
        ) : (
          /* 浏览态：按顶级类目分组，组标题可折叠 */
          <div className="flex flex-col gap-1">
            {groups.map((group) => {
              const isCollapsed = collapsed.includes(group.key);
              const label =
                group.label || t("desktop.launcher.categoryUncategorized");
              const shown = visibleGroupItems(group, expandedGroups.includes(group.key));
              const Chevron = isCollapsed ? ChevronRight : ChevronDown;
              return (
                <div data-ctx-row key={group.key} className="flex flex-col">
                  <button
                    type="button"
                    onClick={() => toggleGroup(group.key)}
                    aria-expanded={!isCollapsed}
                    title={t("desktop.launcher.toggleGroup")}
                    className="flex items-center gap-1 rounded-ctl px-1 py-0.5 text-left transition-colors hover:bg-white/5"
                  >
                    <Chevron className="h-3 w-3 shrink-0 text-slate-500" />
                    <span className="min-w-0 flex-1 truncate text-micro font-semibold text-slate-400">
                      {label}
                    </span>
                    <span className="shrink-0 text-micro text-slate-600">
                      {group.items.length}
                    </span>
                  </button>
                  {!isCollapsed && (
                    <div className="flex flex-col gap-0.5">
                      {group.items.length === 0 ? (
                        <div className="px-1.5 py-1 text-micro text-slate-600">
                          {t("desktop.launcher.categoryEmpty")}
                        </div>
                      ) : (
                        shown.items.map((item) => renderItemButton(item))
                      )}
                      {shown.hidden > 0 && (
                        <button
                          type="button"
                          onClick={() => setExpandedGroups((prev) => [...prev, group.key])}
                          className="rounded-ctl px-1.5 py-1 text-left text-micro text-slate-500 transition-colors hover:bg-white/5 hover:text-slate-300"
                        >
                          {t("desktop.launcher.showRest", { count: shown.hidden })}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
