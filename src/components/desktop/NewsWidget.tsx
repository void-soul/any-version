import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { RefreshCw, Rss } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import { articleHttpUrl } from "../rssData";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { formatMoment, openModuleSafely } from "./widgetUtils";

interface RssSource {
  url: string;
  name: string;
}

interface RssConfig {
  sources: RssSource[];
  is_first_launch: boolean;
}

interface FeedArticle {
  title: string;
  link: string;
  pubDate: number | null;
  source: string;
}

const MAX_ARTICLES = 30;
const MAX_SOURCES = 4;

function parseFeedXml(xml: string, fallbackSource: string): FeedArticle[] {
  const parser = new DOMParser();
  let doc = parser.parseFromString(xml, "text/xml");
  if (doc.querySelector("parsererror")) {
    doc = parser.parseFromString(xml, "text/html");
  }
  const feedTitle =
    doc.querySelector("channel > title, feed > title")?.textContent?.trim() || fallbackSource;
  const parseDate = (raw: string): number | null => {
    if (!raw.trim()) return null;
    const ts = Date.parse(raw);
    return Number.isNaN(ts) ? null : ts;
  };
  const articles: FeedArticle[] = [];
  const items = doc.querySelectorAll("item");
  if (items.length > 0) {
    items.forEach((item) => {
      const title = item.querySelector("title")?.textContent?.trim() || "";
      let link = item.querySelector("link")?.textContent?.trim() || "";
      if (!link) {
        link =
          item.querySelector("link")?.getAttribute("href") ||
          item.querySelector("guid")?.textContent?.trim() ||
          "";
      }
      const pubDate = parseDate(item.querySelector("pubDate, date, pubdate")?.textContent || "");
      articles.push({ title, link: articleHttpUrl(link) ?? "", pubDate, source: feedTitle });
    });
    return articles;
  }
  doc.querySelectorAll("entry").forEach((entry) => {
    const title = entry.querySelector("title")?.textContent?.trim() || "";
    const linkNode = entry.querySelector("link");
    let link = linkNode?.getAttribute("href") || linkNode?.textContent?.trim() || "";
    if (!link) link = entry.querySelector("id")?.textContent?.trim() || "";
    const pubDate = parseDate(
      entry.querySelector("published, updated")?.textContent || "",
    );
    articles.push({ title, link: articleHttpUrl(link) ?? "", pubDate, source: feedTitle });
  });
  return articles;
}

/** 资讯小组件：拉取并解析 RSS/Atom 源，展示最新文章并可点击打开。 */
export default function NewsWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const configuredSource =
    typeof widget.config.sourceUrl === "string" ? widget.config.sourceUrl : "";
  const [config, setConfig] = useState<RssConfig | null>(null);
  const [articles, setArticles] = useState<FeedArticle[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const load = useCallback(() => {
    invoke<RssConfig>("get_rss_config")
      .then(async (cfg) => {
        if (!mountedRef.current) return;
        setConfig(cfg);
        const all = cfg.sources;
        const selected = configuredSource
          ? all.filter((source) => source.url === configuredSource)
          : all;
        const sources = selected.slice(0, MAX_SOURCES);
        if (sources.length === 0) {
          if (mountedRef.current) {
            setArticles([]);
            setLoading(false);
          }
          return;
        }
        const batches = await Promise.all(
          sources.map(async (source) => {
            try {
              const xml = await invoke<string>("fetch_rss_feed", { url: source.url });
              return parseFeedXml(xml, source.name || source.url);
            } catch (err) {
              reportInvokeError(err, "desktop.news.fetch");
              return [] as FeedArticle[];
            }
          }),
        );
        if (!mountedRef.current) return;
        const merged = batches
          .flat()
          .filter((article) => article.title)
          .sort((a, b) => (b.pubDate ?? 0) - (a.pubDate ?? 0))
          .slice(0, MAX_ARTICLES);
        setArticles(merged);
        setError("");
        setLoading(false);
      })
      .catch((err) => {
        if (!mountedRef.current) return;
        setError(String(err));
        setLoading(false);
        reportInvokeError(err, "desktop.news.load");
      });
  }, [configuredSource]);

  const initialRef = useRef(true);
  useEffect(() => {
    if (initialRef.current) {
      initialRef.current = false;
      return;
    }
    setLoading(true);
    load();
  }, [load]);

  useVisibleInterval(() => {
    if (!document.hidden) load();
  }, 300000);

  const changeSource = (next: string) => {
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, sourceUrl: next })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.news.saveSource",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  const openArticle = (article: FeedArticle) => {
    if (!article.link) return;
    openUrl(article.link).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.news.openUrl",
        notify: true,
        message: t("desktop.news.openFailed"),
      }),
    );
  };

  const sources = config?.sources ?? [];

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 pt-1.5">
        <select
          aria-label={t("desktop.news.source")}
          value={configuredSource}
          onChange={(event) => changeSource(event.target.value)}
          className="ui-input h-7 min-w-0 flex-1 px-1.5 text-tiny"
        >
          <option value="">{t("desktop.news.allSources")}</option>
          {sources.map((source) => (
            <option key={source.url} value={source.url}>
              {source.name || source.url}
            </option>
          ))}
        </select>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={() => {
            setLoading(true);
            load();
          }}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && articles.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.news.loadFailed")}
          </div>
        ) : loading && articles.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : config && sources.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Rss className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.news.noSources")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely("news", "desktop.news.open", t("desktop.openModuleFailed"))
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.news.open")}
            </button>
          </div>
        ) : articles.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Rss className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.news.empty")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely("news", "desktop.news.open", t("desktop.openModuleFailed"))
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.news.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {articles.map((article, index) => (
              <button
                key={`${article.link}-${index}`}
                type="button"
                disabled={!article.link}
                onClick={() => openArticle(article)}
                title={article.title}
                className="flex w-full flex-col items-start gap-0.5 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5 disabled:cursor-default disabled:hover:bg-transparent"
              >
                <span className="w-full truncate text-caption text-slate-200">{article.title}</span>
                <span className="flex w-full items-center gap-1.5 text-micro text-slate-500">
                  <span className="truncate">{article.source}</span>
                  {article.pubDate !== null && (
                    <span className="ml-auto shrink-0 tabular-nums">
                      {formatMoment(article.pubDate)}
                    </span>
                  )}
                </span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
