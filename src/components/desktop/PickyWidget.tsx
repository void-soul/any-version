import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bookmark, CheckCircle2, Circle, RefreshCw } from "lucide-react";
import { desktopApi } from "./desktopApi";
import { hostOf, type PickyBookmark, type PickyState } from "../PickyPanel.model";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

const RECENT_LIMIT = 20;

function asBool(value: unknown): boolean {
  return value === true || value === 1 || value === "1" || value === "true";
}

/** Picky 小组件：显示待整理数量与书签列表，支持筛选待整理与切换归档状态。 */
export default function PickyWidget() {
  const { t } = useTranslation();
  const [state, setState] = useState<PickyState | null>(null);
  const [onlyUnrefined, setOnlyUnrefined] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);

  const refresh = useCallback(() => {
    invoke<PickyState>("picky_get_state")
      .then((next) => {
        setState({
          ...next,
          bookmarks: next.bookmarks.map((b) => ({
            ...b,
            refined: asBool(b.refined),
            metaFetched: asBool(b.metaFetched),
          })),
        });
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.picky.getState");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 30000);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen("picky-bookmark-updated", () => {
      if (!disposed) refresh();
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.picky.listen");
      });
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      disposed = true;
      unlisten?.();
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh]);

  const snapshot = useMemo(() => {
    const bookmarks = state?.bookmarks ?? [];
    const unrefined = bookmarks.filter((b) => !b.refined).length;
    const filtered = onlyUnrefined ? bookmarks.filter((b) => !b.refined) : bookmarks;
    const recent = [...filtered]
      .sort((a, b) => (b.createdAt || "").localeCompare(a.createdAt || ""))
      .slice(0, RECENT_LIMIT);
    return { unrefined, total: bookmarks.length, recent };
  }, [state, onlyUnrefined]);

  const openBookmark = (bookmark: PickyBookmark) => {
    if (!bookmark.url) return;
    openUrl(bookmark.url).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.picky.openUrl",
        notify: true,
        message: t("desktop.picky.openFailed"),
      }),
    );
  };

  const toggleRefined = (bookmark: PickyBookmark) => {
    if (busyId) return;
    setBusyId(bookmark.id);
    invoke("picky_set_refined", { id: bookmark.id, refined: !bookmark.refined })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.picky.setRefined",
          notify: true,
          message: t("desktop.picky.refineFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const openPicky = () => {
    desktopApi.openModule("picky").catch((err) => reportInvokeError(err, "desktop.picky.open"));
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 py-1.5">
        <button
          type="button"
          onClick={openPicky}
          className="flex items-center gap-1.5 rounded-ctl px-1.5 h-6 text-caption font-semibold text-slate-200 hover:bg-white/10"
        >
          <Bookmark className="h-3.5 w-3.5 text-rose-400" />
          {t("desktop.picky.unread")}
          <span className="rounded bg-rose-500/15 px-1.5 text-rose-300">{snapshot.unrefined}</span>
        </button>
        <button
          type="button"
          aria-pressed={onlyUnrefined}
          onClick={() => setOnlyUnrefined((v) => !v)}
          className={`rounded-ctl px-1.5 h-6 text-tiny transition-colors ${
            onlyUnrefined
              ? "bg-rose-500/20 text-rose-300"
              : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          {t("desktop.picky.onlyUnrefined")}
        </button>
        <span className="truncate text-tiny text-slate-500">
          {t("desktop.picky.items", { count: snapshot.total })}
        </span>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={refresh}
          className="ml-auto flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && !state ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.picky.loadFailed")}
          </div>
        ) : loading && !state ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : snapshot.recent.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.picky.empty")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {snapshot.recent.map((bookmark) => (
              <div data-ctx-row
                key={bookmark.id}
                className="group flex items-center gap-1 rounded-ctl px-1 py-1 transition-colors hover:bg-white/5"
              >
                <button
                  type="button"
                  disabled={!bookmark.url}
                  onClick={() => openBookmark(bookmark)}
                  className="flex min-w-0 flex-1 flex-col items-start gap-0.5 text-left disabled:cursor-default"
                  title={bookmark.title}
                >
                  <span className="flex w-full items-center gap-1.5">
                    {!bookmark.refined && (
                      <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-rose-400" />
                    )}
                    <span className="min-w-0 flex-1 truncate text-caption text-slate-200">
                      {bookmark.title || bookmark.url || bookmark.id}
                    </span>
                  </span>
                  {bookmark.url && (
                    <span className="truncate text-micro text-slate-500">{hostOf(bookmark.url)}</span>
                  )}
                </button>
                <button
                  type="button"
                  disabled={busyId === bookmark.id}
                  aria-label={
                    bookmark.refined
                      ? t("desktop.picky.markUnrefined")
                      : t("desktop.picky.markRefined")
                  }
                  title={
                    bookmark.refined
                      ? t("desktop.picky.markUnrefined")
                      : t("desktop.picky.markRefined")
                  }
                  onClick={() => toggleRefined(bookmark)}
                  className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl transition-colors disabled:opacity-40 ${
                    bookmark.refined
                      ? "text-emerald-400"
                      : "text-slate-500 opacity-0 group-hover:opacity-100 hover:bg-white/10 hover:text-emerald-300"
                  }`}
                >
                  {bookmark.refined ? (
                    <CheckCircle2 className="h-3.5 w-3.5" />
                  ) : (
                    <Circle className="h-3.5 w-3.5" />
                  )}
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
