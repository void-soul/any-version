import { readRssCache, writeRssCache, articleHttpUrl } from "./rssData";
import { btnPrimary, btnSecondary } from "./shared/Button";
import { useState, useEffect, useMemo, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import { 
  Rss, 
  Settings2, 
  Clock, 
  ExternalLink, 
  RefreshCw, 
  Plus, 
  Trash2, 
  Calendar,
  AlertTriangle,
  CheckCircle,
  Bookmark,
  BookmarkCheck
} from "lucide-react";

interface RssArticle {
  title: string;
  link: string;
  pubDate: Date | null;
  summary: string;
  source: string;
}

interface RssSource {
  url: string;
  name: string;
}

interface RssConfig {
  sources: RssSource[];
  is_first_launch: boolean;
}

/** 来源徽标：首字母头像 + 来源名 */
function SourceBadge({ source }: { source: string }) {
  const { t } = useTranslation();
  const initial = (source.trim().charAt(0) || "?").toUpperCase();
  return (
    <span
      className="px-1 py-0.5 rounded-md flex items-center gap-1 text-micro font-bold border bg-white/5 border-white/10 text-slate-300"
      title={t("rss.sourceBadge")}
    >
      <span className="w-3.5 h-3.5 rounded flex items-center justify-center text-micro font-black shrink-0 bg-slate-600/40 text-slate-300">
        {initial}
      </span>
      {source}
    </span>
  );
}

function stripHtml(html: string): string {
  // 使用 DOMParser 提取纯文本：解析阶段不会执行脚本，避免 <img onerror> 等
  // 远程/不可信 RSS 内容在插入 DOM 时触发 XSS。
  const doc = new DOMParser().parseFromString(html, "text/html");
  const text = doc.body?.textContent || "";
  return text.slice(0, 180).trim() + (text.length > 180 ? "..." : "");
}

function parseRssXml(xmlStr: string, _feedUrl: string, customName?: string): RssArticle[] {
  const parser = new DOMParser();
  let xmlDoc: Document = parser.parseFromString(xmlStr, "text/xml");
  
  // Detect parser error and fallback to text/html if needed
  const parserError = xmlDoc.querySelector("parsererror");
  if (parserError) {
    xmlDoc = parser.parseFromString(xmlStr, "text/html");
  }

  // 优先使用用户自定义名称，否则回退到 feed 标题
  let feedTitle = "";
  if (customName && customName.trim()) {
    feedTitle = customName.trim();
  } else {
    const titleNode = xmlDoc.querySelector("channel > title, feed > title");
    if (titleNode) {
      feedTitle = titleNode.textContent || "";
    }
  }

  const articles: RssArticle[] = [];

  // Parse RSS format items
  const items = xmlDoc.querySelectorAll("item");
  if (items.length > 0) {
    items.forEach((item) => {
      const title = item.querySelector("title")?.textContent || "";
      
      let link = item.querySelector("link")?.textContent || "";
      if (!link) {
        const linkNode = item.querySelector("link");
        if (linkNode) {
          link = linkNode.getAttribute("href") || linkNode.getAttribute("url") || "";
        }
      }
      if (!link) {
        const guid = item.querySelector("guid")?.textContent || "";
        if (guid.startsWith("http://") || guid.startsWith("https://")) {
          link = guid;
        }
      }

      const description = item.querySelector("description")?.textContent || 
                          item.querySelector("encoded")?.textContent || 
                          item.querySelector("content")?.textContent || "";
      
      const pubDateStr = item.querySelector("pubDate, date, pubdate")?.textContent || "";
      let pubDate: Date | null = null;
      if (pubDateStr) {
        const d = new Date(pubDateStr);
        if (!isNaN(d.getTime())) {
          pubDate = d;
        }
      }

      articles.push({
        title: title.trim(),
        link: link.trim(),
        pubDate,
        summary: stripHtml(description),
        source: feedTitle.trim(),
      });
    });
    return articles;
  }

  // Parse Atom format entries
  const entries = xmlDoc.querySelectorAll("entry");
  if (entries.length > 0) {
    entries.forEach((entry) => {
      const title = entry.querySelector("title")?.textContent || "";
      
      let link = "";
      const linkNode = entry.querySelector("link");
      if (linkNode) {
        link = linkNode.getAttribute("href") || linkNode.textContent || "";
      }
      if (!link) {
        const idNode = entry.querySelector("id");
        if (idNode && (idNode.textContent?.startsWith("http://") || idNode.textContent?.startsWith("https://"))) {
          link = idNode.textContent;
        }
      }
      
      const summary = entry.querySelector("summary, content")?.textContent || "";
      
      const pubDateStr = entry.querySelector("published, updated")?.textContent || "";
      let pubDate: Date | null = null;
      if (pubDateStr) {
        const d = new Date(pubDateStr);
        if (!isNaN(d.getTime())) {
          pubDate = d;
        }
      }

      articles.push({
        title: title.trim(),
        link: link.trim(),
        pubDate,
        summary: stripHtml(summary),
        source: feedTitle.trim(),
      });
    });
  }

  return articles;
}

export default function RssReader() {
  const { t } = useTranslation();
  const [sources, setSources] = useState<RssSource[]>([]);
  const [articles, setArticles] = useState<RssArticle[]>([]);
  const [loading, setLoading] = useState<boolean>(false);
  const refreshGeneration = useRef(0);
  const configInFlight = useRef(false);
  const [configSaving, setConfigSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  
  // Date filter state
  const [dateFilter, setDateFilter] = useState<"all" | "today" | "3days" | "week" | "custom">("today");
  const [customStartDate, setCustomStartDate] = useState<string>("");
  const [customEndDate, setCustomEndDate] = useState<string>("");

  // Source name filter ("" = 全部来源)
  const [sourceFilter, setSourceFilter] = useState<string>("");

  // Configuration modal state
  const [showConfig, setShowConfig] = useState<boolean>(false);
  const [editSources, setEditSources] = useState<RssSource[]>([]);
  const [configLoaded, setConfigLoaded] = useState(false); // 整份覆盖保存，读到原列表前不能打开编辑
  const [newSourceUrl, setNewSourceUrl] = useState<string>("");
  const [newSourceName, setNewSourceName] = useState<string>("");
  const [testStatus, setTestStatus] = useState<Record<string, "testing" | "success" | "error">>({});
  const [configMessage, setConfigMessage] = useState<string | null>(null);

  // Current view: "feed" = all articles, "favorites" = bookmarked
  const [view, setView] = useState<"feed" | "favorites">("feed");

  // Deleted articles state (stores article links as unique identifiers)
  const [deletedLinks, setDeletedLinks] = useState<Set<string>>(new Set());

  // Favorites state — stores full RssArticle objects keyed by articleId
  const [favorites, setFavorites] = useState<Map<string, RssArticle>>(new Map());

  // Load deleted links and favorites from localStorage on mount
  useEffect(() => {
    const stored = localStorage.getItem("rss_deleted_links");
    if (stored) {
      try {
        const parsed = JSON.parse(stored);
        if (Array.isArray(parsed)) setDeletedLinks(new Set(parsed));
      } catch (e) {
        console.error("解析已读 RSS 链接失败:", e);
      }
    }
    const favStored = localStorage.getItem("rss_favorites");
    if (favStored) {
      try {
        const parsed: [string, RssArticle][] = JSON.parse(favStored);
        if (Array.isArray(parsed)) {
          const restored = new Map<string, RssArticle>(
            parsed.map(([id, a]) => [id, { ...a, pubDate: a.pubDate ? new Date(a.pubDate as any) : null }])
          );
          setFavorites(restored);
        }
      } catch (e) {
        console.error("解析收藏 RSS 数据失败:", e);
      }
    }
  }, []);

  // Handle deleting an article
  const handleDeleteArticle = (id: string, e: React.MouseEvent) => {
    e.stopPropagation(); // Stop click from propagating to the article card (which opens the article)
    const newDeleted = new Set(deletedLinks);
    newDeleted.add(id);
    setDeletedLinks(newDeleted);
    localStorage.setItem("rss_deleted_links", JSON.stringify(Array.from(newDeleted)));
  };

  // Clear all deleted links (restore deleted articles)
  const handleRestoreArticles = () => {
    setDeletedLinks(new Set());
    localStorage.removeItem("rss_deleted_links");
  };

  // Toggle favorite
  const handleToggleFavorite = (article: RssArticle, e: React.MouseEvent) => {
    e.stopPropagation();
    const id = article.link || article.title;
    const next = new Map(favorites);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.set(id, article);
    }
    setFavorites(next);
    localStorage.setItem("rss_favorites", JSON.stringify(Array.from(next.entries())));
  };

  // Remove a favorite (from favorites view)
  const handleRemoveFavorite = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    const next = new Map(favorites);
    next.delete(id);
    setFavorites(next);
    localStorage.setItem("rss_favorites", JSON.stringify(Array.from(next.entries())));
  };

  // Load config & sources
  const loadRssConfig = async () => {
    const generation = refreshGeneration.current;
    try {
      const res = await invoke<RssConfig>("get_rss_config");
      if (refreshGeneration.current !== generation) return [];
      setSources(res.sources);
      setConfigLoaded(true);
      return res.sources;
    } catch (err: any) {
      if (refreshGeneration.current === generation) setError(t("rss.loadCfgFail", { err: err.message || err }));
      return [];
    }
  };

  // Fetch articles from all sources
  const fetchAllFeeds = async (feedSources: RssSource[], force = false) => {
    const generation = ++refreshGeneration.current;
    if (feedSources.length === 0) {
      setArticles([]);
      setLoading(false);
      setError(t("rss.noSources"));
      return;
    }

    setLoading(true);
    setError(null);
    const now = Date.now();
    const cacheDuration = 24 * 60 * 60 * 1000; // 24 hours in milliseconds

    // ── Phase 1: 获取所有 XML（并行网络 I/O，不阻塞主线程） ──
    const feedData: { source: RssSource; xml?: string }[] = [];
    const errors: string[] = [];

    await Promise.all(
      feedSources.map(async ({ url, name }) => {
        try {
          let xmlText = "";
          let useCache = false;

          if (!force) {
            const cached = readRssCache(localStorage, `rss_cache_${url}`, now, cacheDuration);
            if (cached !== null) { xmlText = cached; useCache = true; }
          }
          if (!useCache) {
            xmlText = await invoke<string>("fetch_rss_feed", { url });
            if (refreshGeneration.current !== generation) return;
            writeRssCache(localStorage, `rss_cache_${url}`, xmlText, now);
          }

          feedData.push({ source: { url, name }, xml: xmlText });
        } catch (err: any) {
          console.error(`Fetch feed error for ${url}:`, err);
          writeRssCache(localStorage, `rss_cache_${url}`, "", now);
          errors.push(`${name || url}: ${err.message || err}`);
        }
      })
    );

    // ── Phase 2: 逐源解析，每个源之间 yield 事件循环，避免主线程长时间阻塞 ──
    if (refreshGeneration.current !== generation) return;
    const allArticles: RssArticle[] = [];
    for (const { source, xml } of feedData) {
      if (refreshGeneration.current !== generation) return;
      try {
        if (xml) {
          const parsed = parseRssXml(xml, source.url, source.name);
          allArticles.push(...parsed);
        }
      } catch (err: any) {
        errors.push(`${source.name || source.url}: ${err.message || err}`);
      }
      // 让出主线程，允许 UI 更新
      await new Promise((resolve) => setTimeout(resolve, 0));
    }

    // Sort articles by published date descending；无日期视为最新排最前
    allArticles.sort((a, b) => {
      if (!a.pubDate && !b.pubDate) return 0;
      if (!a.pubDate) return -1;
      if (!b.pubDate) return 1;
      return b.pubDate.getTime() - a.pubDate.getTime();
    });

    if (refreshGeneration.current !== generation) return;
    if (allArticles.length > 0 || errors.length === 0) setArticles(allArticles);
    setLoading(false);

    if (errors.length > 0 && allArticles.length === 0) {
      setError(t("rss.allFeedsFail", { errors: errors.join("\n") }));
    } else if (errors.length > 0) {
      setError(t("rss.partialFail"));
    }
  };

  // 延迟初始化：让 UI 先完成首帧渲染，再开始抓取/解析 RSS
  useEffect(() => {
    let disposed = false;
    const start = () => {
      if (disposed) return;
      void loadRssConfig().then((list) => { if (!disposed && list.length > 0) void fetchAllFeeds(list, false); });
    };
    const timer = window.setTimeout(start, 100);
    return () => { disposed = true; window.clearTimeout(timer); refreshGeneration.current++; };
  }, []);

  // 当前资讯中出现的所有来源名称（用于按名称筛选）
  const availableSources = useMemo(() => {
    const set = new Set<string>();
    articles.forEach((a) => {
      if (a.source) set.add(a.source);
    });
    return Array.from(set).sort();
  }, [articles]);

  // Filtered articles
  const filteredArticles = useMemo(() => {
    const now = new Date();
    return articles.filter((article) => {
      // 过滤掉已删除（已读）的资讯
      const articleId = article.link || article.title;
      if (deletedLinks.has(articleId)) return false;

      // 按来源名称筛选
      if (sourceFilter && article.source !== sourceFilter) return false;

      // 无日期文章始终保留，否则默认“今天”过滤会全部隐藏。
      if (!article.pubDate) return true;
      if (dateFilter === "all") return true;

      const diffTime = now.getTime() - article.pubDate.getTime();
      const diffDays = diffTime / (1000 * 60 * 60 * 24);

      if (dateFilter === "today") {
        return diffDays <= 1;
      }
      if (dateFilter === "3days") {
        return diffDays <= 3;
      }
      if (dateFilter === "week") {
        return diffDays <= 7;
      }
      if (dateFilter === "custom") {
        const itemTime = article.pubDate.getTime();
        const start = customStartDate ? new Date(customStartDate + "T00:00:00").getTime() : 0;
        const end = customEndDate ? new Date(customEndDate + "T23:59:59").getTime() : Infinity;
        return itemTime >= start && itemTime <= end;
      }
      return true;
    });
  }, [articles, dateFilter, customStartDate, customEndDate, deletedLinks, sourceFilter]);

  // Article open helper
  const handleOpenArticle = async (url: string) => {
    const safeUrl = articleHttpUrl(url);
    if (!safeUrl) { setError(t("rss.invalidArticleLink")); return; }
    try { await openUrl(safeUrl); }
    catch (error) { setError(t("rss.openArticleFail", { err: String(error) })); }
  };

  // Test RSS link
  const testRssUrl = async (url: string) => {
    const trimmed = url.trim();
    if (!trimmed) return;

    setTestStatus(prev => ({ ...prev, [trimmed]: "testing" }));
    try {
      const xmlText = await invoke<string>("fetch_rss_feed", { url: trimmed });
      parseRssXml(xmlText, trimmed); // will throw error if invalid
      setTestStatus(prev => ({ ...prev, [trimmed]: "success" }));
    } catch (err) {
      console.error(err);
      setTestStatus(prev => ({ ...prev, [trimmed]: "error" }));
    }
  };

  // Add source to edit list
  const handleAddSource = () => {
    const trimmed = newSourceUrl.trim();
    if (!trimmed) return;
    if (editSources.some((s) => s.url === trimmed)) {
      setConfigMessage(t("rss.alreadyInList"));
      return;
    }
    setEditSources([...editSources, { url: trimmed, name: newSourceName.trim() }]);
    setNewSourceUrl("");
    setNewSourceName("");
    setConfigMessage(null);
  };

  // Update a source name in the edit list
  const handleUpdateSourceName = (url: string, name: string) => {
    setEditSources(editSources.map((s) => (s.url === url ? { ...s, name } : s)));
  };

  // Remove source from edit list
  const handleRemoveSource = (url: string) => {
    setEditSources(editSources.filter((s) => s.url !== url));
    const newStatus = { ...testStatus };
    delete newStatus[url];
    setTestStatus(newStatus);
  };

  // Save config
  const handleSaveConfig = async () => {
    if (configInFlight.current) return;
    configInFlight.current = true;
    setConfigSaving(true);
    try {
      const cleaned = editSources.map((s) => ({ url: s.url, name: s.name.trim() }));
      await invoke("set_rss_sources", { sources: cleaned });
      setSources(cleaned);
      // 若当前来源筛选项已不存在，则重置
      if (sourceFilter && !cleaned.some((s) => s.name === sourceFilter)) {
        setSourceFilter("");
      }
      setShowConfig(false);
      setConfigMessage(null);
      fetchAllFeeds(cleaned);
    } catch (err: any) {
      setConfigMessage(t("rss.saveFail", { err: err.message || err }));
    } finally { configInFlight.current = false; setConfigSaving(false); }
  };

  // Format date helper
  const formatDate = (date: Date | null) => {
    if (!date) return t("rss.newest");
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, "0");
    const d = String(date.getDate()).padStart(2, "0");
    const hh = String(date.getHours()).padStart(2, "0");
    const mm = String(date.getMinutes()).padStart(2, "0");
    return `${y}-${m}-${d} ${hh}:${mm}`;
  };

  return (
    <div className="flex-grow flex flex-col min-h-0 bg-slate-950/20 text-slate-100 rounded-card overflow-hidden border border-white/5">
      {/* 统一工具条 —— 单行 */}
      <div className="px-6 pt-2 pb-3 flex items-center gap-2 flex-shrink-0 border-b border-white/5 overflow-x-auto whitespace-nowrap scrollbar-none">
        {/* 视图切换 */}
        <div className="flex items-center gap-0.5 bg-white/5 border border-white/5 rounded-ctl p-0.5">
          <button
            onClick={() => setView("feed")}
            className={`px-2.5 py-1 rounded-md text-tiny font-semibold flex items-center gap-1 transition-all cursor-pointer ${
              view === "feed" ? "bg-[var(--module-accent)] text-white" : "text-slate-400 hover:text-slate-200 hover:bg-white/5"
            }`}
          >
            <Rss className="w-3 h-3" />
            {t("rss.allNews")}
          </button>
          <button
            onClick={() => setView("favorites")}
            className={`px-2.5 py-1 rounded-md text-tiny font-semibold flex items-center gap-1 transition-all cursor-pointer ${
              view === "favorites" ? "bg-[var(--module-accent)] text-white" : "text-slate-400 hover:text-slate-200 hover:bg-white/5"
            }`}
          >
            <Bookmark className="w-3 h-3" />
            {t("rss.myFavs")}
            {favorites.size > 0 && (
              <span className={`text-micro font-bold px-1 rounded ${
                view === "favorites" ? "bg-[color-mix(in_srgb,var(--module-accent)_70%,black)] text-[var(--module-accent)]" : "bg-white/10 text-slate-400"
              }`}>{favorites.size}</span>
            )}
          </button>
        </div>

        <div className="w-px h-3 bg-white/10" />

        {/* 操作按钮 */}
        <button
          onClick={() => fetchAllFeeds(sources, true)}
          disabled={loading || view === "favorites"}
          className="px-2.5 py-1 rounded-md text-tiny font-semibold text-slate-400 hover:text-slate-200 hover:bg-white/5 transition-all flex items-center gap-1 cursor-pointer disabled:opacity-50"
        >
          <RefreshCw className={`w-3 h-3 ${loading ? "animate-spin" : ""}`} />
          {t("rss.refresh")}
        </button>
        <button
          disabled={!configLoaded}
          onClick={() => { setEditSources(sources); setShowConfig(true); }}
          className="px-2.5 py-1 rounded-md text-tiny font-semibold text-slate-400 hover:text-slate-200 hover:bg-white/5 transition-all flex items-center gap-1 cursor-pointer"
        >
          <Settings2 className="w-3 h-3" />
          {t("rss.configSources")}
        </button>

        <div className="w-px h-3 bg-white/10" />

        {/* 来源筛选 —— 仅资讯视图且存在多个来源时 */}
        {view === "feed" && availableSources.length > 0 && (
          <div className="flex items-center gap-1 flex-shrink-0">
            <Rss className="w-3 h-3 text-slate-500" />
            <select
              value={sourceFilter}
              onChange={(e) => setSourceFilter(e.target.value)}
              className="ui-input rounded-md px-2 py-1 text-tiny text-slate-300 focus:outline-none focus:border-[var(--module-accent)] cursor-pointer max-w-[140px]"
              title={t("rss.filterBySource")}
            >
              <option value="">{t("rss.allSources")}</option>
              {availableSources.map((name) => (
                <option key={name} value={name}>{name}</option>
              ))}
            </select>
          </div>
        )}

        {view === "feed" && availableSources.length > 0 && <div className="w-px h-3 bg-white/10" />}

        {/* 过滤时间 —— 仅资讯视图 */}
        {view === "feed" && (
          <div className="flex items-center gap-1 flex-1 overflow-x-auto whitespace-nowrap scrollbar-none">
            <span className="text-tiny text-slate-500 font-semibold flex items-center gap-1 mr-0.5 flex-shrink-0">
              <Clock className="w-3 h-3" />
            </span>
            {[
              { key: "all", label: t("rss.filterAll") },
              { key: "today", label: t("rss.filterToday") },
              { key: "3days", label: t("rss.filter3d") },
              { key: "week", label: t("rss.filterWeek") },
              { key: "custom", label: t("rss.filterCustom") }
            ].map((item) => (
              <button
                key={item.key}
                onClick={() => setDateFilter(item.key as any)}
                className={`px-2 py-1 rounded-md text-tiny font-medium transition-all cursor-pointer flex-shrink-0 ${
                  dateFilter === item.key
                    ? "bg-orange-600 text-white"
                    : "text-slate-400 hover:text-slate-200 hover:bg-white/5"
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>
        )}

        {/* 恢复已读 */}
        {view === "feed" && deletedLinks.size > 0 && (
          <button
            onClick={handleRestoreArticles}
            className="px-2 py-1 rounded-md text-tiny font-medium text-[var(--module-accent)] hover:text-[var(--module-accent-strong)] hover:bg-[var(--module-accent-soft)] transition-all cursor-pointer flex items-center gap-1 flex-shrink-0"
            title={t("rss.restoreReadTitle")}
          >
            <RefreshCw className="w-3 h-3" />
            {t("rss.restoreRead", { count: deletedLinks.size })}
          </button>
        )}

        {/* 自定义日期 —— 仅自定义过滤时 */}
        {view === "feed" && dateFilter === "custom" && (
          <div className="flex items-center gap-1 text-tiny flex-shrink-0">
            <input
              type="date"
              value={customStartDate}
              onChange={(e) => setCustomStartDate(e.target.value)}
              className="ui-input rounded-md px-2 py-0.5 text-slate-300 focus:outline-none"
            />
            <span className="text-slate-600">-</span>
            <input
              type="date"
              value={customEndDate}
              onChange={(e) => setCustomEndDate(e.target.value)}
              className="ui-input rounded-md px-2 py-0.5 text-slate-300 focus:outline-none"
            />
          </div>
        )}
      </div>

      {/* 错误提示 */}
      {error && (
        <div role="alert" className="mx-4 mt-4 p-3 bg-red-500/10 border border-red-500/20 text-tiny text-red-400 rounded-card flex items-start gap-2">
          <AlertTriangle className="w-4 h-4 flex-shrink-0 mt-0.5" />
          <div className="whitespace-pre-line">{error}</div>
        </div>
      )}

      {/* 内容主体 */}
      <div className="flex-grow min-h-0 overflow-y-auto p-4 space-y-3">

        {/* ── 收藏视图 ── */}
        {view === "favorites" ? (
          favorites.size === 0 ? (
            <div className="h-64 border border-dashed border-white/5 rounded-panel flex flex-col items-center justify-center text-slate-500 p-8 text-center bg-white/[0.01]">
              <Bookmark className="w-10 h-10 text-slate-700 mb-3" />
              <span className="text-body font-bold text-slate-400">{t("rss.noFavs")}</span>
              <span className="text-tiny text-slate-600 mt-1 max-w-[260px]">
                {t("rss.noFavsDesc", { icon: "" })}
              </span>
            </div>
          ) : (
            Array.from(favorites.values()).map((article, idx) => {
              const articleId = article.link || article.title;
              return (
                <div data-ctx-row="click"
                  key={`fav-${articleId}-${idx}`}
                  onClick={() => handleOpenArticle(article.link)}
                  className="p-3.5 rounded-card border border-amber-500/20 bg-amber-500/5 hover:border-amber-400/40 hover:bg-amber-500/10 transition-all duration-200 cursor-pointer group flex flex-col gap-2 relative overflow-hidden"
                >
                  <div className="absolute right-0 top-0 w-24 h-24 bg-amber-500/5 blur-2xl rounded-full group-hover:bg-amber-500/10 transition-all pointer-events-none" />
                  <div className="flex items-center justify-between gap-4">
                    <div className="flex items-center gap-2 flex-wrap">
                      <SourceBadge source={article.source} />
                      <span className="text-tiny text-slate-500 flex items-center gap-1">
                        <Calendar className="w-3 h-3" />
                        {formatDate(article.pubDate)}
                      </span>
                    </div>
                    <div className="flex items-center gap-2 flex-shrink-0">
                      <button
                        onClick={(e) => handleRemoveFavorite(articleId, e)}
                        className="p-1 rounded-md text-amber-500/50 hover:text-red-400 hover:bg-red-500/10 opacity-0 group-hover:opacity-100 transition-all duration-200 cursor-pointer"
                        title={t("rss.unfav")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                      <BookmarkCheck className="w-3.5 h-3.5 text-amber-400 flex-shrink-0" />
                      <ExternalLink className="w-3.5 h-3.5 text-slate-500 group-hover:text-amber-400 transition-all" />
                    </div>
                  </div>
                  <h3 className="text-body font-bold text-slate-200 group-hover:text-white transition-all leading-relaxed">
                    {article.title || t("rss.noTitle")}
                  </h3>
                  {article.summary && (
                    <p className="text-tiny text-slate-400 leading-relaxed font-sans line-clamp-2">
                      {article.summary}
                    </p>
                  )}
                </div>
              );
            })
          )
        ) : (
          /* ── 普通资讯视图 ── */
          loading ? (
            <div className="h-48 flex flex-col items-center justify-center text-slate-500">
              <RefreshCw className="w-8 h-8 animate-spin mb-2 text-blue-500" />
              <span className="text-caption">{t("rss.parsing")}</span>
            </div>
          ) : filteredArticles.length === 0 ? (
            <div className="h-64 border border-dashed border-white/5 rounded-panel flex flex-col items-center justify-center text-slate-500 p-8 text-center bg-white/[0.01]">
              <Rss className="w-10 h-10 text-slate-700 mb-2 animate-pulse" />
              <span className="text-body font-bold text-slate-400">{t("rss.noNews")}</span>
              <span className="text-tiny text-slate-600 mt-1 max-w-[280px]">
                {t("rss.noNewsDesc")}
              </span>
            </div>
          ) : (
            filteredArticles.map((article, idx) => {
              const articleId = article.link || article.title;
              const isFavorited = favorites.has(articleId);
              return (
                <div data-ctx-row="click"
                  key={`${articleId}-${idx}`}
                  onClick={() => handleOpenArticle(article.link)}
                  className="p-3.5 rounded-card border border-white/5 bg-slate-900/30 hover:border-[var(--module-accent-ring)] hover:bg-slate-900/50 transition-all duration-200 cursor-pointer group flex flex-col gap-2 relative overflow-hidden"
                >
                  {/* 光晕装饰效果 */}
                  <div className="absolute right-0 top-0 w-24 h-24 bg-[var(--module-accent-soft)] blur-2xl rounded-full group-hover:bg-[var(--module-accent-soft)] transition-all pointer-events-none" />
                  <div className="flex items-center justify-between gap-4">
                    <div className="flex items-center gap-2 flex-wrap">
                      <SourceBadge source={article.source} />
                      <span className="text-tiny text-slate-500 flex items-center gap-1">
                        <Calendar className="w-3 h-3" />
                        {formatDate(article.pubDate)}
                      </span>
                    </div>
                    <div className="flex items-center gap-2 flex-shrink-0">
                      {/* 收藏按钮：已收藏时常驻，未收藏时 hover 显示 */}
                      <button
                        onClick={(e) => handleToggleFavorite(article, e)}
                        className={`p-1 rounded-md transition-all duration-200 cursor-pointer ${
                          isFavorited
                            ? "text-amber-400 hover:text-amber-300 hover:bg-amber-500/10"
                            : "text-slate-500 hover:text-amber-400 hover:bg-amber-500/10 opacity-0 group-hover:opacity-100"
                        }`}
                        title={isFavorited ? t("rss.unfavTitle") : t("rss.favTitle")}
                      >
                        {isFavorited
                          ? <BookmarkCheck className="w-3.5 h-3.5" />
                          : <Bookmark className="w-3.5 h-3.5" />}
                      </button>
                      <button
                        onClick={(e) => handleDeleteArticle(articleId, e)}
                        className="p-1 rounded-md text-slate-500 hover:text-red-400 hover:bg-red-500/10 opacity-0 group-hover:opacity-100 transition-all duration-200 cursor-pointer"
                        title={t("rss.deleteTitle")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                      <ExternalLink className="w-3.5 h-3.5 text-slate-500 group-hover:text-[var(--module-accent)] transition-all" />
                    </div>
                  </div>
                  <h3 className="text-body font-bold text-slate-200 group-hover:text-white transition-all leading-relaxed">
                    {article.title || t("rss.noTitle")}
                  </h3>
                  {article.summary && (
                    <p className="text-tiny text-slate-400 leading-relaxed font-sans line-clamp-2">
                      {article.summary}
                    </p>
                  )}
                </div>
              );
            })
          )
        )}
      </div>

      {/* 配置模态窗 */}
      {showConfig && (
        <div className="fixed inset-0 modal-mask bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4">
          <div role="dialog" aria-modal="true" aria-label={t("rss.feedManage")} aria-busy={configSaving} className="ui-modal w-full max-w-lg shadow-2xl flex flex-col max-h-[85vh] overflow-hidden">
            <fieldset disabled={configSaving} className="contents">
            {/* Header */}
            <div className="p-4 border-b border-white/5 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Settings2 className="w-4.5 h-4.5 text-blue-400" />
                <h3 className="text-body font-bold text-slate-200">{t("rss.feedManage")}</h3>
              </div>
              <button 
                onClick={() => {
                  setShowConfig(false);
                  setConfigMessage(null);
                }}
                disabled={configSaving} className="ui-btn ui-btn-ghost h-8 px-2"
              >
                {t("rss.close")}
              </button>
            </div>

            {/* Input to add */}
            <div className="p-4 border-b border-white/5 bg-white/[0.01]">
              <div className="flex gap-2">
                <input
                  type="text"
                  placeholder={t("rss.namePh")}
                  value={newSourceName}
                  onChange={(e) => setNewSourceName(e.target.value)}
                  className="w-[130px] flex-shrink-0 ui-input rounded-ctl px-2.5 py-1.5 text-caption text-slate-200 placeholder-slate-500 focus:outline-none focus:border-[var(--module-accent-ring)]"
                />
                <input
                  type="text"
                  placeholder={t("rss.urlPh")}
                  value={newSourceUrl}
                  onChange={(e) => setNewSourceUrl(e.target.value)}
                  className="flex-1 ui-input rounded-ctl px-2.5 py-1.5 text-caption text-slate-200 placeholder-slate-500 focus:outline-none focus:border-[var(--module-accent-ring)]"
                />
                <button
                  onClick={() => testRssUrl(newSourceUrl)}
                  disabled={!newSourceUrl.trim()}
                  className="px-2.5 py-1 rounded-ctl ui-btn text-tiny text-slate-300 disabled:opacity-40 cursor-pointer flex-shrink-0"
                >
                  {t("rss.testLink")}
                </button>
                <button
                  onClick={handleAddSource}
                  disabled={!newSourceUrl.trim()}
                  className="px-3 py-1 rounded-ctl bg-[var(--module-accent)] hover:bg-[var(--module-accent-strong)] text-white text-tiny font-semibold disabled:opacity-40 cursor-pointer flex-shrink-0 flex items-center gap-0.5"
                >
                  <Plus className="w-3 h-3" /> {t("rss.add")}
                </button>
              </div>
              {configMessage && (
                <div className="text-tiny text-red-400 mt-2 flex items-center gap-1 font-medium">
                  <AlertTriangle className="w-3.5 h-3.5" />
                  {configMessage}
                </div>
              )}
            </div>

            {/* List */}
            <div className="flex-grow overflow-y-auto p-4 space-y-2">
              <div className="text-tiny font-bold text-slate-500 mb-1">{t("rss.curSources", { count: editSources.length })}</div>
              {editSources.length === 0 ? (
                <div className="py-8 text-center text-caption text-slate-600">{t("rss.noFeeds")}</div>
              ) : (
                editSources.map(({ url, name }) => {
                  const status = testStatus[url];
                  return (
                    <div data-ctx-row
                      key={url}
                      className="p-2.5 rounded-card bg-white/5 border border-white/5 flex items-center justify-between gap-3 text-tiny"
                    >
                      <div className="flex flex-col gap-1 min-w-0 flex-1">
                        <input
                          type="text"
                          value={name}
                          placeholder={t("rss.editNamePh")}
                          onChange={(e) => handleUpdateSourceName(url, e.target.value)}
                          className="w-full max-w-[200px] ui-input rounded-md px-2 py-1 text-tiny text-slate-200 placeholder-slate-500 focus:outline-none focus:border-[var(--module-accent-ring)]"
                        />
                        <div className="flex items-center gap-1.5">
                          <span className="rounded px-1 py-0.5 text-micro font-semibold bg-white/5 text-slate-500 border border-white/5">
                            RSS
                          </span>
                          <span className="font-mono text-slate-400 break-all truncate max-w-[280px] select-all" title={url}>{url}</span>
                        </div>
                      </div>
                      
                      <div className="flex items-center gap-2 flex-shrink-0">
                        {status === "testing" && (
                          <span className="text-yellow-500 font-semibold flex items-center gap-0.5">
                            <RefreshCw className="w-3 h-3 animate-spin" />
                            {t("rss.testing")}
                          </span>
                        )}
                        {status === "success" && (
                          <span className="text-green-400 font-semibold flex items-center gap-0.5">
                            <CheckCircle className="w-3 h-3" />
                            {t("rss.valid")}
                          </span>
                        )}
                        {status === "error" && (
                          <span className="text-red-400 font-semibold flex items-center gap-0.5">
                            <AlertTriangle className="w-3 h-3" />
                            {t("rss.invalid")}
                          </span>
                        )}
                        {!status && (
                          <button
                            onClick={() => testRssUrl(url)}
                            className="ui-link cursor-pointer"
                          >
                            {t("rss.test")}
                          </button>
                        )}
                        
                        <button
                          onClick={() => handleRemoveSource(url)}
                          className="p-1 hover:bg-red-500/10 rounded text-slate-400 hover:text-red-400 transition-all cursor-pointer"
                          title={t("rss.deleteFeed")}
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })
              )}
            </div>

            {/* Footer */}
            <div className="p-4 border-t border-white/5 bg-slate-900/20 flex justify-end gap-2">
              <button
                onClick={() => {
                  setShowConfig(false);
                  setConfigMessage(null);
                }}
                disabled={configSaving}
                className={btnSecondary}
              >
                {t("rss.cancel")}
              </button>
              <button
                onClick={handleSaveConfig}
                disabled={configSaving}
                className={btnPrimary}
              >
                {t("rss.saveChanges")}
              </button>
            </div>
            </fieldset>
          </div>
        </div>
      )}
    </div>
  );
}
