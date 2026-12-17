import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { Copy, Languages, Loader2, X } from "lucide-react";
import { recognizeText } from "./api";

interface OcrPanelProps {
  pngBase64: string;
  autoTranslate: boolean;
  onClose: () => void;
}

async function copyToClipboard(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch (err) {
      console.warn("[screenshot] clipboard API 写入失败，回退 execCommand", err);
    }
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  const ok = document.execCommand("copy");
  document.body.removeChild(area);
  if (!ok) throw new Error("复制到剪贴板失败");
}

/** 截图文字识别面板：显示可编辑的 OCR 结果，支持复制与调用翻译模块翻译。 */
export default function OcrPanel({ pngBase64, autoTranslate, onClose }: OcrPanelProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(true);
  const [text, setText] = useState("");
  const [engine, setEngine] = useState("");
  const [fallback, setFallback] = useState("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [translating, setTranslating] = useState(false);
  const [translated, setTranslated] = useState("");
  const [translateError, setTranslateError] = useState("");

  const translate = async (source: string) => {
    const value = source.trim();
    if (!value) return;
    setTranslating(true);
    setTranslateError("");
    setTranslated("");
    try {
      const result = await invoke<string>("translate_text", {
        text: value,
        providerId: null,
        modelId: null,
        targetLang: "中文",
      });
      setTranslated(result);
    } catch (err) {
      setTranslateError(`${t("screenshot.ocrTranslateFailed")}: ${String(err)}`);
    } finally {
      setTranslating(false);
    }
  };

  useEffect(() => {
    let disposed = false;
    (async () => {
      setLoading(true);
      setError("");
      setEngine("");
      setFallback("");
      try {
        const result = await recognizeText(pngBase64);
        if (disposed) return;
        setEngine(result.engine);
        setFallback(result.fallback ?? "");
        setText(result.text);
        if (!result.text.trim()) {
          setError(t("screenshot.ocrEmpty"));
        } else if (autoTranslate) {
          await translate(result.text);
        }
      } catch (err) {
        if (!disposed) setError(String(err));
      } finally {
        if (!disposed) setLoading(false);
      }
    })();
    return () => {
      disposed = true;
    };
    // 仅在打开面板时识别一次；translate/t 变化不应重新触发 OCR
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pngBase64, autoTranslate]);

  const copyText = async () => {
    if (!text.trim()) return;
    try {
      await copyToClipboard(text);
      setNotice(t("screenshot.ocrCopied"));
    } catch (err) {
      setNotice(String(err));
    }
  };

  const copyTranslated = async () => {
    if (!translated.trim()) return;
    try {
      await copyToClipboard(translated);
      setNotice(t("screenshot.ocrTranslatedCopied"));
    } catch (err) {
      setNotice(String(err));
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55">
      <div className="flex max-h-[86vh] w-[min(760px,92vw)] flex-col rounded-xl border border-white/10 bg-slate-900/95 text-slate-100 shadow-2xl">
        <div className="flex items-center gap-2 border-b border-white/10 px-4 py-2.5">
          <span className="text-sm font-medium">{t("screenshot.ocrTitle")}</span>
          {engine && (
            <span className="text-tiny text-slate-400" title={fallback || undefined}>
              {t("screenshot.ocrEngineLabel")}
              {engine === "offline" ? t("screenshot.ocrEngineOffline") : t("screenshot.ocrEngineSystem")}
            </span>
          )}
          <span className="flex-1" />
          <button
            type="button"
            title={t("screenshot.close")}
            aria-label={t("screenshot.close")}
            onClick={onClose}
            className="rounded-md p-1 text-slate-300 hover:bg-white/10 hover:text-white cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <div className="flex flex-col gap-2 overflow-auto px-4 py-3 text-caption">
          {loading ? (
            <div className="flex items-center gap-2 py-3 text-slate-300">
              <Loader2 className="w-4 h-4 animate-spin" />
              {t("screenshot.ocrLoading")}
            </div>
          ) : (
            <>
              {error && <p className="text-amber-300 break-words">{error}</p>}
              {fallback && (
                <p className="text-tiny text-amber-300/80 break-words">
                  {t("screenshot.ocrFallback", { reason: fallback })}
                </p>
              )}
              <textarea
                value={text}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Escape") {
                    event.preventDefault();
                    event.stopPropagation();
                    onClose();
                  }
                }}
                aria-label={t("screenshot.ocrTitle")}
                placeholder={t("screenshot.ocrEmpty")}
                spellCheck={false}
                className="min-h-[120px] w-full resize-y rounded-md border border-white/10 bg-black/30 p-2 text-sm leading-relaxed text-slate-100 outline-none focus:border-sky-400/60"
              />
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  title={t("screenshot.ocrCopy")}
                  aria-label={t("screenshot.ocrCopy")}
                  disabled={!text.trim()}
                  onClick={() => void copyText()}
                  className="flex items-center rounded-md bg-sky-500/20 p-1.5 text-sky-200 hover:bg-sky-500/30 disabled:opacity-30 disabled:cursor-default cursor-pointer"
                >
                  <Copy className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  disabled={!text.trim() || translating}
                  onClick={() => void translate(text)}
                  className="flex items-center gap-1 rounded-md bg-sky-500/20 px-2.5 py-1 text-sky-200 hover:bg-sky-500/30 disabled:opacity-30 disabled:cursor-default cursor-pointer"
                >
                  {translating ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Languages className="w-3.5 h-3.5" />}
                  {translating ? t("screenshot.ocrTranslating") : t("screenshot.ocrTranslate")}
                </button>
                {notice && <span className="text-slate-300">{notice}</span>}
              </div>
              {translateError && <p className="text-red-300 break-words">{translateError}</p>}
              {translated && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-slate-400">{t("screenshot.ocrTranslationTitle")}</span>
                  <textarea
                    value={translated}
                    readOnly
                    spellCheck={false}
                    aria-label={t("screenshot.ocrTranslationTitle")}
                    className="min-h-[100px] w-full resize-y rounded-md border border-white/10 bg-black/30 p-2 text-sm leading-relaxed text-slate-100 outline-none"
                  />
                  <div>
                    <button
                      type="button"
                      title={t("screenshot.ocrCopyTranslation")}
                      aria-label={t("screenshot.ocrCopyTranslation")}
                      onClick={() => void copyTranslated()}
                      className="flex items-center rounded-md bg-sky-500/20 p-1.5 text-sky-200 hover:bg-sky-500/30 cursor-pointer"
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
