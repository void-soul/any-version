import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Check, Copy, History, Loader2, Trash2, X } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import { reportInvokeError } from "../../utils/invokeOrReport";

const TARGET_LANGS = ["中文", "English", "日本語", "한국어", "Français", "Deutsch", "Русский", "Español"];
const DEFAULT_TARGET = "中文";

interface TranslateConfig {
  providerId: string | null;
  modelId: string | null;
  targetLang: string | null;
}

interface HistoryEntry {
  id: string;
  source: string;
  result: string;
  target: string;
  provider: string;
  model: string;
  ts: number;
  pinned?: boolean;
}

/** 翻译小组件：输入文本、选择目标语言并展示/复制翻译结果，支持历史回填。 */
export default function TranslateWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const initialTarget =
    typeof widget.config.targetLang === "string" && widget.config.targetLang
      ? widget.config.targetLang
      : null;
  const [target, setTarget] = useState(initialTarget ?? DEFAULT_TARGET);
  const [source, setSource] = useState("");
  const [result, setResult] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const providerRef = useRef<TranslateConfig>({ providerId: null, modelId: null, targetLang: null });
  const copyTimer = useRef<number | null>(null);

  const loadHistory = useCallback(() => {
    setHistoryLoading(true);
    invoke<HistoryEntry[]>("translate_history_list")
      .then((list) => setHistory(list))
      .catch((err) => reportInvokeError(err, "desktop.translate.history"))
      .finally(() => setHistoryLoading(false));
  }, []);

  useEffect(() => {
    let disposed = false;
    invoke<TranslateConfig>("get_translate_config")
      .then((cfg) => {
        if (disposed) return;
        providerRef.current = cfg;
        if (!initialTarget && cfg.targetLang && TARGET_LANGS.includes(cfg.targetLang)) {
          setTarget(cfg.targetLang);
        }
      })
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.translate.getConfig");
      });
    return () => {
      disposed = true;
      if (copyTimer.current) window.clearTimeout(copyTimer.current);
    };
  }, [initialTarget]);

  const changeTarget = (next: string) => {
    setTarget(next);
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, targetLang: next })
      .catch((err) => reportInvokeError(err, "desktop.translate.saveTarget"));
  };

  const translate = () => {
    const text = source.trim();
    if (!text) {
      setError(t("desktop.translate.empty"));
      return;
    }
    if (loading) return;
    setLoading(true);
    setError("");
    const { providerId, modelId } = providerRef.current;
    invoke<string>("translate_text", { text, providerId, modelId, targetLang: target })
      .then((translated) => {
        setResult(translated);
        loadHistory();
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.translate.translate");
      })
      .finally(() => setLoading(false));
  };

  const copy = () => {
    if (!result) return;
    navigator.clipboard
      .writeText(result)
      .then(() => {
        setCopied(true);
        if (copyTimer.current) window.clearTimeout(copyTimer.current);
        copyTimer.current = window.setTimeout(() => setCopied(false), 1500);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.translate.copy",
          notify: true,
          message: t("desktop.translate.copyFailed"),
        }),
      );
  };

  const toggleHistory = () => {
    const next = !historyOpen;
    setHistoryOpen(next);
    if (next) loadHistory();
  };

  const applyHistory = (entry: HistoryEntry) => {
    setSource(entry.source);
    setResult(entry.result);
    if (TARGET_LANGS.includes(entry.target)) {
      changeTarget(entry.target);
    }
    setError("");
    setHistoryOpen(false);
  };

  const removeHistory = (id: string) => {
    invoke("translate_history_delete", { id })
      .then(() => loadHistory())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.translate.deleteHistory",
          notify: true,
          message: t("desktop.translate.historyDeleteFailed"),
        }),
      );
  };

  const clearHistory = () => {
    invoke("translate_history_clear")
      .then(() => loadHistory())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.translate.clearHistory",
          notify: true,
          message: t("desktop.translate.historyClearFailed"),
        }),
      );
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="relative flex min-h-12 flex-1">
        <textarea
          value={source}
          onChange={(e) => {
            setSource(e.target.value);
            if (error) setError("");
          }}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
              e.preventDefault();
              translate();
            }
          }}
          placeholder={t("desktop.translate.inputPlaceholder")}
          className="ui-input desktop-widget-scroll h-full w-full resize-none px-2 py-1.5 pr-7 text-caption"
        />
        {source && (
          <button
            type="button"
            title={t("desktop.translate.clearInput")}
            aria-label={t("desktop.translate.clearInput")}
            onClick={() => {
              setSource("");
              setError("");
            }}
            className="absolute right-1.5 top-1.5 flex h-5 w-5 items-center justify-center rounded-ctl text-slate-500 hover:bg-white/10 hover:text-slate-200"
          >
            <X className="h-3 w-3" />
          </button>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <select
          aria-label={t("desktop.translate.targetLang")}
          value={target}
          onChange={(e) => changeTarget(e.target.value)}
          className="ui-input h-7 min-w-0 flex-1 px-1.5 text-tiny"
        >
          {TARGET_LANGS.map((lang) => (
            <option key={lang} value={lang}>
              {lang}
            </option>
          ))}
        </select>
        <button
          type="button"
          onClick={translate}
          disabled={loading}
          className="ui-btn ui-btn-primary flex h-7 items-center gap-1 px-2.5 text-tiny disabled:opacity-50"
        >
          {loading && <Loader2 className="h-3 w-3 animate-spin" />}
          {t("desktop.translate.translate")}
        </button>
        <button
          type="button"
          aria-pressed={historyOpen}
          title={t("desktop.translate.history")}
          aria-label={t("desktop.translate.history")}
          onClick={toggleHistory}
          className={`ui-btn h-7 w-7 ${historyOpen ? "text-[var(--module-accent,#10b981)]" : ""}`}
        >
          <History className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={copy}
          disabled={!result}
          title={t("desktop.translate.copy")}
          aria-label={t("desktop.translate.copy")}
          className="ui-btn h-7 w-7 disabled:opacity-40"
        >
          {copied ? <Check className="h-3.5 w-3.5 text-emerald-400" /> : <Copy className="h-3.5 w-3.5" />}
        </button>
      </div>
      {error && <div className="shrink-0 truncate text-tiny text-rose-300">{error}</div>}
      {historyOpen ? (
        <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto rounded-ctl border border-white/5 bg-white/[0.03] px-2 py-1.5">
          <div className="mb-1 flex items-center justify-between gap-2">
            <span className="text-tiny font-semibold text-slate-300">
              {t("desktop.translate.history")}
            </span>
            <button
              type="button"
              disabled={history.length === 0}
              onClick={clearHistory}
              title={t("desktop.translate.historyClear")}
              className="rounded-ctl px-1.5 text-micro text-slate-400 hover:bg-white/10 hover:text-rose-300 disabled:opacity-40"
            >
              {t("desktop.translate.historyClear")}
            </button>
          </div>
          {historyLoading && history.length === 0 ? (
            <div className="py-3 text-center text-tiny text-slate-500">
              {t("desktop.loading")}
            </div>
          ) : history.length === 0 ? (
            <div className="py-3 text-center text-tiny text-slate-500">
              {t("desktop.translate.historyEmpty")}
            </div>
          ) : (
            <div className="flex flex-col gap-0.5">
              {history.slice(0, 20).map((entry) => (
                <div data-ctx-row
                  key={entry.id}
                  className="group flex items-center gap-1 rounded-ctl px-1 py-1 hover:bg-white/5"
                >
                  <button
                    type="button"
                    onClick={() => applyHistory(entry)}
                    className="min-w-0 flex-1 text-left"
                    title={entry.source}
                  >
                    <span className="block truncate text-caption text-slate-200">
                      {entry.source}
                    </span>
                    <span className="block truncate text-tiny text-slate-500">{entry.result}</span>
                  </button>
                  <span className="shrink-0 rounded bg-white/5 px-1 text-micro text-slate-400">
                    {entry.target}
                  </span>
                  <button
                    type="button"
                    aria-label={t("desktop.translate.historyDelete")}
                    title={t("desktop.translate.historyDelete")}
                    onClick={() => removeHistory(entry.id)}
                    className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-500 hover:bg-white/10 hover:text-rose-300"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      ) : (
        <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto rounded-ctl border border-white/5 bg-white/[0.03] px-2 py-1.5 text-caption">
          {result ? (
            <div className="select-text cursor-text whitespace-pre-wrap break-words text-slate-200">{result}</div>
          ) : (
            <div className="text-tiny text-slate-500">{t("desktop.translate.resultPlaceholder")}</div>
          )}
        </div>
      )}
    </div>
  );
}
