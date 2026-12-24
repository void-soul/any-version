import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Copy, ExternalLink, FileImage, Image as ImageIcon, Pin, Trash2 } from "lucide-react";
import type { ScreenshotHistoryEntry } from "./api";
import { formatHistoryBytes, formatHistoryTime, historySourceKey } from "./historyFormat";
import { loadHistoryImageUrl } from "./historyImageCache";

const PAGE_SIZE = 24;

interface ScreenshotHistoryListProps {
  entries: ScreenshotHistoryEntry[];
  busyId: string | null;
  onPreview: (entry: ScreenshotHistoryEntry) => void;
  onCopy: (entry: ScreenshotHistoryEntry) => void;
  onCopyFile: (entry: ScreenshotHistoryEntry) => void;
  onPin: (entry: ScreenshotHistoryEntry) => void;
  onReveal: (entry: ScreenshotHistoryEntry) => void;
  onDelete: (entry: ScreenshotHistoryEntry) => void;
}

function HistoryThumb({ id }: { id: string }) {
  const [src, setSrc] = useState("");
  useEffect(() => {
    let alive = true;
    loadHistoryImageUrl(id)
      .then((url) => {
        if (alive) setSrc(url);
      })
      .catch((err) => {
        console.warn("[screenshot] 加载历史缩略图失败", err);
      });
    return () => {
      alive = false;
    };
  }, [id]);
  if (!src) {
    return (
      <div className="w-28 h-20 rounded-md bg-white/5 border border-white/10 flex items-center justify-center flex-shrink-0">
        <ImageIcon className="w-5 h-5 text-slate-600" />
      </div>
    );
  }
  return (
    <img
      src={src}
      alt=""
      draggable={false}
      className="w-28 h-20 rounded-md object-contain bg-black/40 border border-white/10 flex-shrink-0"
    />
  );
}

function RowAction({
  title,
  disabled,
  danger,
  onClick,
  children,
}: {
  title: string;
  disabled?: boolean;
  danger?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={onClick}
      className={`p-1.5 rounded-md cursor-pointer transition disabled:opacity-30 ${
        danger
          ? "text-red-300 hover:bg-red-500/15"
          : "text-slate-300 hover:bg-white/10 hover:text-white"
      }`}
    >
      {children}
    </button>
  );
}

/** 截图历史列表：分页渲染缩略图，提供复制图像 / 复制文件 / 贴图 / 定位 / 删除。 */
export default function ScreenshotHistoryList({
  entries,
  busyId,
  onPreview,
  onCopy,
  onCopyFile,
  onPin,
  onReveal,
  onDelete,
}: ScreenshotHistoryListProps) {
  const { t } = useTranslation();
  const [visible, setVisible] = useState(PAGE_SIZE);

  useEffect(() => {
    setVisible(PAGE_SIZE);
  }, [entries]);

  const shown = entries.slice(0, visible);
  return (
    <div className="space-y-2">
      {shown.map((entry) => (
        <div data-ctx-row
          key={entry.id}
          className="flex items-center gap-3 rounded-card border border-white/10 bg-white/[0.03] p-2.5 transition hover:bg-white/[0.06]"
        >
          <button
            type="button"
            onClick={() => onPreview(entry)}
            title={t("screenshot.historyPreviewTitle")}
            aria-label={t("screenshot.historyPreviewTitle")}
            className="cursor-pointer rounded-md focus:outline-none focus:ring-1 focus:ring-[var(--module-accent)]"
          >
            <HistoryThumb id={entry.id} />
          </button>
          <div className="min-w-0 flex-1 space-y-1">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="text-body text-slate-100">{`${entry.width} × ${entry.height}`}</span>
              <span className="rounded-full border border-sky-400/30 bg-sky-500/10 px-2 py-0.5 text-micro text-sky-300">
                {t(historySourceKey(entry.source))}
              </span>
              <span className="text-tiny text-slate-500">{formatHistoryBytes(entry.bytes)}</span>
            </div>
            <p className="text-tiny text-slate-500">{formatHistoryTime(entry.createdAt)}</p>
            {entry.savedPath && (
              <p className="text-tiny text-slate-500 truncate" title={entry.savedPath}>
                {entry.savedPath}
              </p>
            )}
          </div>
          <div className="flex items-center gap-1 flex-shrink-0">
            <RowAction
              title={t("screenshot.historyCopy")}
              disabled={busyId === entry.id}
              onClick={() => onCopy(entry)}
            >
              <Copy className="w-4 h-4" />
            </RowAction>
            <RowAction
              title={t("screenshot.copyFile")}
              disabled={busyId === entry.id}
              onClick={() => onCopyFile(entry)}
            >
              <FileImage className="w-4 h-4" />
            </RowAction>
            <RowAction
              title={t("screenshot.pin")}
              disabled={busyId === entry.id}
              onClick={() => onPin(entry)}
            >
              <Pin className="w-4 h-4" />
            </RowAction>
            <RowAction
              title={t("screenshot.historyReveal")}
              disabled={busyId === entry.id}
              onClick={() => onReveal(entry)}
            >
              <ExternalLink className="w-4 h-4" />
            </RowAction>
            <RowAction
              title={t("screenshot.historyDelete")}
              disabled={busyId === entry.id}
              danger
              onClick={() => onDelete(entry)}
            >
              <Trash2 className="w-4 h-4" />
            </RowAction>
          </div>
        </div>
      ))}
      {entries.length > visible && (
        <div className="flex justify-center pt-1">
          <button
            type="button"
            onClick={() => setVisible((count) => count + PAGE_SIZE)}
            className="ui-btn px-4 h-8"
          >
            {t("screenshot.historyLoadMore")}
          </button>
        </div>
      )}
    </div>
  );
}
