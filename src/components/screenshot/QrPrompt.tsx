import { useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Copy, ExternalLink, QrCode, X } from "lucide-react";

interface QrPromptProps {
  codes: string[];
  onClose: () => void;
}

function isHttpUrl(value: string): boolean {
  return /^https?:\/\//i.test(value.trim());
}

const actionButton =
  "flex items-center gap-1 rounded-md bg-sky-500/20 px-2 py-1 text-caption text-sky-200 cursor-pointer transition hover:bg-sky-500/30";

/** 选区内识别到二维码后的处理提示：复制内容 / 打开链接（仅 http/https）/ 忽略。 */
export default function QrPrompt({ codes, onClose }: QrPromptProps) {
  const { t } = useTranslation();
  const [status, setStatus] = useState("");
  const [statusError, setStatusError] = useState(false);

  const copy = (value: string) => {
    void navigator.clipboard.writeText(value).then(
      () => {
        setStatusError(false);
        setStatus(t("screenshot.qrCopied"));
      },
      (err) => {
        setStatusError(true);
        setStatus(t("screenshot.qrCopyFailed", { error: String(err) }));
      },
    );
  };

  const open = (value: string) => {
    const url = value.trim();
    if (!isHttpUrl(url)) return;
    void openUrl(url).catch((err) => {
      setStatusError(true);
      setStatus(t("screenshot.qrOpenFailed", { error: String(err) }));
    });
  };

  return (
    <div className="pointer-events-none fixed inset-x-0 top-4 z-50 flex justify-center px-4">
      <div
        className="pointer-events-auto w-full max-w-[520px] rounded-lg border border-sky-400/40 bg-slate-900/95 p-3 text-slate-100 shadow-2xl"
        onContextMenu={(event) => {
          event.preventDefault();
          event.stopPropagation();
          onClose();
        }}
      >
        <div className="flex items-center gap-2 text-caption font-semibold">
          <QrCode className="h-4 w-4 text-sky-300" />
          <span>{t("screenshot.qrFoundTitle")}</span>
          <span className="flex-1" />
          <button
            type="button"
            title={t("screenshot.qrIgnore")}
            aria-label={t("screenshot.qrIgnore")}
            onClick={onClose}
            className="flex h-6 w-6 items-center justify-center rounded-md text-slate-300 cursor-pointer hover:bg-white/10"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="mt-2 max-h-56 space-y-2 overflow-auto">
          {codes.map((code, index) => (
            <div data-ctx-row key={`${index}-${code}`} className="rounded-md bg-black/30 p-2">
              <p className="break-all text-caption text-sky-100 select-text">{code}</p>
              <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  title={t("screenshot.qrCopy")}
                  onClick={() => copy(code)}
                  className={actionButton}
                >
                  <Copy className="h-3.5 w-3.5" />
                  {t("screenshot.qrCopy")}
                </button>
                {isHttpUrl(code) && (
                  <button
                    type="button"
                    title={t("screenshot.qrOpenLink")}
                    onClick={() => open(code)}
                    className={actionButton}
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    {t("screenshot.qrOpenLink")}
                  </button>
                )}
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-md px-2 py-1 text-caption text-slate-300 cursor-pointer hover:bg-white/10"
                >
                  {t("screenshot.qrIgnore")}
                </button>
              </div>
            </div>
          ))}
        </div>
        {status && (
          <p
            role="status"
            className={`mt-2 break-words text-caption ${statusError ? "text-red-300" : "text-emerald-300"}`}
          >
            {status}
          </p>
        )}
      </div>
    </div>
  );
}
