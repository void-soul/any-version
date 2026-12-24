import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Loader2, RefreshCw, Search, Sparkles, Star } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import {
  SOURCE_LABELS,
  type FavoriteCategoryNode,
  type FavoriteRow,
  type FavoriteStats,
} from "../favorites/types";
import { AI_TOOL_LABEL } from "../favorites/FavoritesPanel.model";
import { AiResultMarkdown } from "../favorites/FavoritesPanel.AiResultMarkdown";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

const LIST_LIMIT = 30;

interface FlatCategory {
  id: number;
  label: string;
}

interface FavAgentStep {
  step: string;
  text: string;
  tool?: string;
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

/**
 * 收藏小组件：
 * - 普通模式：关键词搜索 + 分类筛选 + 星标切换 + 最近收藏列表；
 * - AI 模式：用一句话描述需求，由检索 Agent 在本地收藏库里找并整理成清单
 *   （用默认模型，不加选择器；Agent 只读，绝不写库）。
 */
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

  const [aiMode, setAiMode] = useState(false);
  const [aiBusy, setAiBusy] = useState(false);
  const [aiResult, setAiResult] = useState("");
  const [aiSteps, setAiSteps] = useState<FavAgentStep[]>([]);
  const [aiError, setAiError] = useState("");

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

  /** AI 检索：provider/model 传 null，由后端回退到默认模型。 */
  const runAiSearch = async () => {
    const prompt = query.trim();
    if (!prompt || aiBusy) return;
    setAiBusy(true);
    setAiError("");
    setAiResult("");
    setAiSteps([]);
    try {
      const reply = await invoke<{ text: string; steps?: FavAgentStep[] }>(
        "fav_agent_search",
        { providerId: null, modelId: null, prompt },
      );
      setAiResult(reply.text ?? "");
      setAiSteps(reply.steps ?? []);
    } catch (err) {
      setAiError(String(err));
    } finally {
      setAiBusy(false);
    }
  };

  const toggleAiMode = () => {
    setAiMode((value) => {
      const next = !value;
      if (next) {
        // 切到 AI 模式：普通关键词筛选不再生效，避免两套结果混在一起。
        setKeyword("");
        setAiResult("");
        setAiSteps([]);
        setAiError("");
      }
      return next;
    });
  };

  const submitSearch = () => {
    if (aiMode) {
      void runAiSearch();
      return;
    }
    setKeyword(query);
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
            submitSearch();
          }}
        >
          <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
          <input
            value={query}
            onChange={(event) => {
              const next = event.target.value;
              setQuery(next);
              if (!next && !aiMode) setKeyword("");
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && aiMode) {
                event.preventDefault();
                void runAiSearch();
              }
            }}
            placeholder={
              aiMode
                ? t("desktop.favorites.aiSearchPlaceholder")
                : t("desktop.favorites.searchPlaceholder")
            }
            title={aiMode ? t("desktop.favorites.aiSearchHint") : undefined}
            className="ui-input h-7 w-full pl-7 pr-2 text-tiny"
          />
        </form>
        <button
          type="button"
          aria-pressed={aiMode}
          title={aiMode ? t("desktop.favorites.aiSearch") : t("desktop.favorites.aiSearchHint")}
          aria-label={t("desktop.favorites.aiSearch")}
          onClick={toggleAiMode}
          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl transition-colors ${
            aiMode
              ? "bg-violet-500/20 text-violet-300"
              : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          <Sparkles className="h-3.5 w-3.5" />
        </button>
        {!aiMode && (
          <>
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
          </>
        )}
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {aiMode ? (
          /* AI 检索结果区 */
          <div className="flex flex-col gap-1.5">
            {aiError && (
              <div className="rounded-ctl border border-rose-500/30 bg-rose-500/10 px-2 py-1.5 text-micro text-rose-300">
                {t("desktop.favorites.aiSearchFailed")}
                <span className="ml-1 break-all text-rose-400/80">{aiError}</span>
              </div>
            )}
            {aiSteps.length > 0 && (
              <div className="max-h-24 overflow-y-auto rounded-ctl border border-white/5 bg-black/30 px-2 py-1.5">
                {aiSteps.map((step, index) => (
                  <div key={index} className="flex gap-1.5 text-micro text-slate-500">
                    <span className="shrink-0 text-slate-600">
                      {AI_TOOL_LABEL[step.tool ?? ""] ??
                        (step.step === "reasoning" ? "思考" : "过程")}
                    </span>
                    <span className="min-w-0 break-all">{step.text.slice(0, 160)}</span>
                  </div>
                ))}
              </div>
            )}
            {aiBusy ? (
              <div className="flex items-center justify-center gap-1.5 py-4 text-caption text-slate-400">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                {t("desktop.favorites.aiSearchRunning")}
              </div>
            ) : aiResult ? (
              <div className="rounded-card border border-white/5 bg-slate-900/30 p-2">
                <AiResultMarkdown text={aiResult} />
              </div>
            ) : !aiError ? (
              <div className="flex h-full items-center justify-center text-caption text-slate-500">
                {t("desktop.favorites.aiSearchHint")}
              </div>
            ) : null}
          </div>
        ) : error && items.length === 0 ? (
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
              <div data-ctx-row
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
