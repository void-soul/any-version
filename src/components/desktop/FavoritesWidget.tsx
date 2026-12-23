import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { RefreshCw, Search, Star } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import {
  SOURCE_LABELS,
  type FavoriteCategoryNode,
  type FavoriteRow,
  type FavoriteStats,
} from "../favorites/types";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

const LIST_LIMIT = 30;

interface FlatCategory {
  id: number;
  label: string;
}

function flattenCategories(
  nodes: FavoriteCategoryNode[],
  depth = 0,
  out: FlatCategory[] = [],
): FlatCategory[] {
  for (const node of nodes) {
    out.push({ id: node.id, label: `${"　".repeat(depth)}${node.name}` });
    if (node.children?.length) flattenCategories(node.children, depth + 1, out);
  }
  return out;
}

/** 收藏小组件：支持搜索、分类筛选、星标切换与最近收藏列表。 */
export default function FavoritesWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const savedCategory =
    typeof widget.config.categoryId === "number" ? widget.config.categoryId : null;
  const [stats, setStats] = useState<FavoriteStats | null>(null);
  const [items, setItems] = useState<FavoriteRow[]>([]);
  const [categories, setCategories] = useState<FavoriteCategoryNode[]>([]);
  const [query, setQuery] = useState("");
  const [keyword, setKeyword] = useState("");
  const [starredOnly, setStarredOnly] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<number | null>(null);
  const initialRef = useRef(true);

  const flatCategories = useMemo(() => flattenCategories(categories), [categories]);

  const refresh = useCallback(() => {
    Promise.all([
      invoke<FavoriteStats>("fav_stats"),
      invoke<FavoriteRow[]>("fav_list", {
        source: null,
        categoryId: savedCategory,
        status: null,
        keyword: keyword.trim() || null,
        sort: "favorited",
        favoritedSince: null,
        starredOnly: starredOnly ? true : null,
        limit: LIST_LIMIT,
      }),
    ])
      .then(([nextStats, nextItems]) => {
        setStats(nextStats);
        setItems(nextItems);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.favorites.load");
      })
      .finally(() => setLoading(false));
  }, [savedCategory, keyword, starredOnly]);

  useVisibleInterval(refresh, 20000);

  useEffect(() => {
    if (initialRef.current) {
      initialRef.current = false;
      return;
    }
    refresh();
  }, [refresh]);

  useEffect(() => {
    invoke<FavoriteCategoryNode[]>("fav_list_categories")
      .then(setCategories)
      .catch((err) => reportInvokeError(err, "desktop.favorites.categories"));
  }, []);

  const openItem = (item: FavoriteRow) => {
    openUrl(item.url).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.favorites.openUrl",
        notify: true,
        message: t("desktop.favorites.openFailed"),
      }),
    );
  };

  const openFavorites = () => {
    desktopApi
      .openModule("favorites")
      .catch((err) => reportInvokeError(err, "desktop.favorites.openModule"));
  };

  const toggleStar = (item: FavoriteRow) => {
    if (busyId !== null) return;
    setBusyId(item.id);
    invoke("fav_set_starred", { id: item.id, starred: !item.isStarred })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.favorites.setStarred",
          notify: true,
          message: t("desktop.favorites.starFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const changeCategory = (next: string) => {
    desktopApi
      .updateWidgetConfig(widget.id, {
        ...widget.config,
        categoryId: next ? Number(next) : null,
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.favorites.saveCategory",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <button
          type="button"
          onClick={openFavorites}
          className="flex items-center gap-1.5 rounded-ctl px-1.5 h-6 text-caption font-semibold text-slate-200 hover:bg-white/10"
        >
          <Star className="h-3.5 w-3.5 text-amber-400" />
          {t("desktop.favorites.total")}
          <span className="rounded bg-white/10 px-1.5 text-slate-100">{stats?.total ?? "–"}</span>
        </button>
        <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-tiny text-amber-300">
          {t("desktop.favorites.unclassified")} {stats?.unclassified ?? "–"}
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
      <div className="flex shrink-0 items-center gap-1.5 pb-1.5">
        <form
          className="relative min-w-0 flex-1"
          onSubmit={(event) => {
            event.preventDefault();
            setKeyword(query);
          }}
        >
          <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
          <input
            value={query}
            onChange={(event) => {
              const next = event.target.value;
              setQuery(next);
              if (!next) setKeyword("");
            }}
            placeholder={t("desktop.favorites.searchPlaceholder")}
            className="ui-input h-7 w-full pl-7 pr-2 text-tiny"
          />
        </form>
        <button
          type="button"
          aria-pressed={starredOnly}
          title={t("desktop.favorites.starredOnly")}
          aria-label={t("desktop.favorites.starredOnly")}
          onClick={() => setStarredOnly((v) => !v)}
          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl transition-colors ${
            starredOnly
              ? "bg-amber-500/20 text-amber-300"
              : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          <Star className="h-3.5 w-3.5" fill={starredOnly ? "currentColor" : "none"} />
        </button>
        <select
          aria-label={t("desktop.favorites.category")}
          value={savedCategory === null ? "" : String(savedCategory)}
          onChange={(event) => changeCategory(event.target.value)}
          className="ui-input h-7 max-w-[92px] px-1.5 text-tiny"
        >
          <option value="">{t("desktop.favorites.allCategories")}</option>
          {flatCategories.map((category) => (
            <option key={category.id} value={String(category.id)}>
              {category.label}
            </option>
          ))}
        </select>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.favorites.loadFailed")}
          </div>
        ) : loading && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.favorites.empty")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {items.map((item) => (
              <div
                key={item.id}
                className="group flex items-center gap-1 rounded-ctl px-1 py-1 transition-colors hover:bg-white/5"
              >
                <button
                  type="button"
                  disabled={busyId === item.id}
                  aria-label={item.isStarred ? t("desktop.favorites.unstar") : t("desktop.favorites.star")}
                  title={item.isStarred ? t("desktop.favorites.unstar") : t("desktop.favorites.star")}
                  onClick={() => toggleStar(item)}
                  className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl transition-colors disabled:opacity-40 ${
                    item.isStarred
                      ? "text-amber-300"
                      : "text-slate-500 opacity-0 group-hover:opacity-100 hover:text-amber-300"
                  }`}
                >
                  <Star className="h-3 w-3" fill={item.isStarred ? "currentColor" : "none"} />
                </button>
                <button
                  type="button"
                  onClick={() => openItem(item)}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left"
                  title={item.title}
                >
                  <span className="shrink-0 rounded bg-white/10 px-1 text-micro text-slate-400">
                    {SOURCE_LABELS[item.source] ?? item.source}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-caption text-slate-200">
                    {item.title}
                  </span>
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
