import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, Clipboard, Image as ImageIcon, Pin, RefreshCw, Type } from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { formatMoment } from "./widgetUtils";

interface ClipboardItem {
  id: number;
  kind: string;
  content: string | null;
  width: number;
  height: number;
  sourceApp: string;
  pinned: boolean;
  createdAt: number;
  formats: string[];
}

const LIMIT = 24;

/** 剪贴板小组件：最近复制内容列表，点击回写剪贴板、可置顶/筛选。 */
export default function ClipboardWidget() {
  const { t } = useTranslation();
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [total, setTotal] = useState(0);
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const initialRef = useRef(true);

  const refresh = useCallback(() => {
    invoke<{ items: ClipboardItem[]; total: number }>("clipboard_get_items", {
      keyword: "",
      kind: null,
      pinnedOnly,
      limit: LIMIT,
      offset: 0,
    })
      .then((res) => {
        setItems(res.items);
        setTotal(res.total);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.clipboard.load");
      })
      .finally(() => setLoading(false));
  }, [pinnedOnly]);

  useVisibleInterval(refresh, 6000);

  useEffect(() => {
    if (initialRef.current) {
      initialRef.current = false;
      return;
    }
    refresh();
  }, [refresh]);

  const copyItem = (item: ClipboardItem) => {
    if (busyId) return;
    setBusyId(item.id);
    invoke("clipboard_copy_item", { id: item.id })
      .then(() => {
        setCopiedId(item.id);
        window.setTimeout(() => setCopiedId((cur) => (cur === item.id ? null : cur)), 1400);
        refresh();
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.clipboard.copy",
          notify: true,
          message: t("desktop.clipboard.copyFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const togglePin = (item: ClipboardItem) => {
    if (busyId) return;
    setBusyId(item.id);
    invoke("clipboard_pin_item", { id: item.id, pinned: !item.pinned })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.clipboard.pin",
          notify: true,
          message: t("desktop.clipboard.pinFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const preview = (item: ClipboardItem) => {
    if (item.kind === "image") {
      return `${t("desktop.clipboard.image")} ${item.width}×${item.height}`;
    }
    const text = (item.content ?? "").replace(/\s+/g, " ").trim();
    return text || `#${item.id}`;
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.clipboard.count", { count: total })}
        </span>
        <button
          type="button"
          aria-pressed={pinnedOnly}
          onClick={() => setPinnedOnly((v) => !v)}
          className={`flex h-6 items-center gap-1 rounded-ctl px-1.5 text-tiny transition-colors ${
            pinnedOnly
              ? "bg-amber-500/20 text-amber-300"
              : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          <Pin className="h-3 w-3" />
          {t("desktop.clipboard.pinnedOnly")}
        </button>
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
        {error && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.clipboard.loadFailed")}
          </div>
        ) : loading && items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-1.5 text-caption text-slate-500">
            <Clipboard className="h-6 w-6 text-slate-600" />
            {t("desktop.clipboard.empty")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {items.map((item) => (
              <div data-ctx-row
                key={item.id}
                className="group flex items-center gap-1 rounded-ctl px-1.5 py-1 transition-colors hover:bg-white/5"
              >
                <button
                  type="button"
                  disabled={busyId === item.id}
                  onClick={() => copyItem(item)}
                  title={preview(item)}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left disabled:opacity-50"
                >
                  <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded bg-white/5 text-slate-400">
                    {copiedId === item.id ? (
                      <Check className="h-3 w-3 text-emerald-400" />
                    ) : item.kind === "image" ? (
                      <ImageIcon className="h-3 w-3" />
                    ) : (
                      <Type className="h-3 w-3" />
                    )}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-caption text-slate-200">
                      {preview(item)}
                    </span>
                    <span className="block truncate text-micro text-slate-500">
                      {[formatMoment(item.createdAt * 1000), item.sourceApp].filter(Boolean).join(" · ")}
                    </span>
                  </span>
                </button>
                <button
                  type="button"
                  disabled={busyId === item.id}
                  aria-label={item.pinned ? t("desktop.clipboard.unpin") : t("desktop.clipboard.pin")}
                  title={item.pinned ? t("desktop.clipboard.unpin") : t("desktop.clipboard.pin")}
                  onClick={() => togglePin(item)}
                  className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl transition-colors disabled:opacity-40 ${
                    item.pinned
                      ? "text-amber-300"
                      : "text-slate-500 opacity-0 group-hover:opacity-100 hover:bg-white/10 hover:text-slate-200"
                  }`}
                >
                  <Pin className="h-3 w-3" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
