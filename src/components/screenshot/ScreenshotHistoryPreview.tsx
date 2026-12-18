import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Copy, ExternalLink, FileImage, Pin, Trash2 } from "lucide-react";
import { SharedButton } from "../shared/Button";
import { SharedModal } from "../shared/Modal";
import type { ScreenshotHistoryEntry } from "./api";
import { formatHistoryBytes, formatHistoryTime, historySourceKey } from "./historyFormat";
import { loadHistoryImageUrl } from "./historyImageCache";

interface ScreenshotHistoryPreviewProps {
  entry: ScreenshotHistoryEntry | null;
  busy: boolean;
  onClose: () => void;
  onCopy: (entry: ScreenshotHistoryEntry) => void;
  onCopyFile: (entry: ScreenshotHistoryEntry) => void;
  onPin: (entry: ScreenshotHistoryEntry) => void;
  onReveal: (entry: ScreenshotHistoryEntry) => void;
  onDelete: (entry: ScreenshotHistoryEntry) => void;
}

/** 截图历史大图预览弹窗：查看原图并执行复制图像 / 复制文件 / 贴图 / 定位 / 删除。 */
export default function ScreenshotHistoryPreview({
  entry,
  busy,
  onClose,
  onCopy,
  onCopyFile,
  onPin,
  onReveal,
  onDelete,
}: ScreenshotHistoryPreviewProps) {
  const { t } = useTranslation();
  const [src, setSrc] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    setSrc("");
    setError("");
    if (!entry) return;
    let alive = true;
    loadHistoryImageUrl(entry.id)
      .then((url) => {
        if (alive) setSrc(url);
      })
      .catch((err) => {
        console.error("[screenshot] 加载历史预览失败", err);
        if (alive) setError(String(err));
      });
    return () => {
      alive = false;
    };
  }, [entry]);

  return (
    <SharedModal
      open={entry !== null}
      onClose={onClose}
      title={t("screenshot.historyPreviewTitle")}
      width={860}
      footer={
        entry ? (
          <>
            <SharedButton variant="danger" disabled={busy} onClick={() => onDelete(entry)}>
              <Trash2 className="w-4 h-4" />
              {t("screenshot.historyDelete")}
            </SharedButton>
            <SharedButton variant="secondary" disabled={busy} onClick={() => onReveal(entry)}>
              <ExternalLink className="w-4 h-4" />
              {t("screenshot.historyReveal")}
            </SharedButton>
            <SharedButton variant="secondary" disabled={busy} onClick={() => onPin(entry)}>
              <Pin className="w-4 h-4" />
              {t("screenshot.pin")}
            </SharedButton>
            <SharedButton variant="secondary" disabled={busy} onClick={() => onCopyFile(entry)}>
              <FileImage className="w-4 h-4" />
              {t("screenshot.copyFile")}
            </SharedButton>
            <SharedButton
              variant="primary"
              title={t("screenshot.historyCopy")}
              aria-label={t("screenshot.historyCopy")}
              disabled={busy}
              onClick={() => onCopy(entry)}
            >
              <Copy className="w-4 h-4" />
            </SharedButton>
          </>
        ) : undefined
      }
    >
      {entry && (
        <>
          <div className="flex items-center justify-center rounded-card border border-white/10 bg-black/40 min-h-[200px] max-h-[60vh] overflow-auto p-2">
            {error ? (
              <p className="text-caption text-red-300 p-4 break-words">{error}</p>
            ) : src ? (
              <img
                src={src}
                alt=""
                draggable={false}
                className="max-w-full max-h-[56vh] object-contain"
              />
            ) : (
              <p className="text-caption text-slate-500 p-4">{t("screenshot.historyLoading")}</p>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-tiny text-slate-400">
            <span>{`${entry.width} × ${entry.height}`}</span>
            <span>{formatHistoryBytes(entry.bytes)}</span>
            <span>{formatHistoryTime(entry.createdAt)}</span>
            <span className="rounded-full border border-sky-400/30 bg-sky-500/10 px-2 py-0.5 text-sky-300">
              {t(historySourceKey(entry.source))}
            </span>
          </div>
          {entry.savedPath && (
            <p className="text-tiny text-slate-500 break-all">{entry.savedPath}</p>
          )}
        </>
      )}
    </SharedModal>
  );
}
