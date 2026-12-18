import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Image as ImageIcon, RefreshCw, Scissors, Trash2 } from "lucide-react";
import { SharedButton } from "../shared/Button";
import { ConfirmDialogHost, type ConfirmRequest } from "../shared/ConfirmDialog";
import { toast } from "../shared/Toast";
import {
  clearHistory,
  copyHistoryToClipboard,
  deleteHistory,
  listHistory,
  pinHistory,
  revealHistory,
  startScreenshot,
  type ScreenshotHistoryEntry,
} from "./api";
import { forgetHistoryImageUrl } from "./historyImageCache";
import ScreenshotHistoryList from "./ScreenshotHistoryList";
import ScreenshotHistoryPreview from "./ScreenshotHistoryPreview";
import ScreenshotSettings from "./ScreenshotSettings";

/** 截图模块页：开始截图、快捷键/保存目录设置与截图历史。 */
export default function ScreenshotPanel() {
  const { t } = useTranslation();
  const [entries, setEntries] = useState<ScreenshotHistoryEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [starting, setStarting] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [hotkey, setHotkey] = useState("");
  const [preview, setPreview] = useState<ScreenshotHistoryEntry | null>(null);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);

  const reload = useCallback(async () => {
    try {
      const list = await listHistory();
      setEntries(list);
      setError("");
      setPreview((current) => {
        if (!current) return null;
        const fresh = list.find((entry) => entry.id === current.id);
        if (!fresh) forgetHistoryImageUrl(current.id);
        return fresh ?? null;
      });
    } catch (err) {
      console.error("[screenshot] 读取截图历史失败", err);
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
    const onFocus = () => {
      void reload();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [reload]);

  const handleStart = async () => {
    if (starting) return;
    setStarting(true);
    try {
      await startScreenshot();
    } catch (err) {
      console.error("[screenshot] 启动截图失败", err);
      toast(String(err), "err");
    } finally {
      setStarting(false);
    }
  };

  const handleCopy = async (entry: ScreenshotHistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    try {
      await copyHistoryToClipboard(entry.id);
      toast(t("screenshot.copied"), "ok");
    } catch (err) {
      console.error("[screenshot] 复制历史截图失败", err);
      toast(String(err), "err");
    } finally {
      setBusyId(null);
    }
  };

  const handleCopyFile = async (entry: ScreenshotHistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    try {
      await copyHistoryToClipboard(entry.id, "file");
      toast(t("screenshot.copiedFile"), "ok");
    } catch (err) {
      console.error("[screenshot] 复制历史截图文件失败", err);
      toast(String(err), "err");
    } finally {
      setBusyId(null);
    }
  };

  const handlePin = async (entry: ScreenshotHistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    try {
      await pinHistory(entry.id);
      toast(t("screenshot.historyPinned"), "ok");
    } catch (err) {
      console.error("[screenshot] 贴图历史截图失败", err);
      toast(String(err), "err");
    } finally {
      setBusyId(null);
    }
  };

  const handleReveal = async (entry: ScreenshotHistoryEntry) => {
    try {
      await revealHistory(entry.id);
    } catch (err) {
      console.error("[screenshot] 定位历史截图失败", err);
      toast(String(err), "err");
    }
  };

  const performDelete = async (entry: ScreenshotHistoryEntry) => {
    try {
      await deleteHistory(entry.id);
      forgetHistoryImageUrl(entry.id);
      setPreview((current) => (current?.id === entry.id ? null : current));
      toast(t("screenshot.historyDeleted"), "ok");
      await reload();
    } catch (err) {
      console.error("[screenshot] 删除历史截图失败", err);
      toast(String(err), "err");
    }
  };

  const handleDelete = (entry: ScreenshotHistoryEntry) => {
    setConfirmRequest({
      title: t("screenshot.historyDeleteTitle"),
      desc: t("screenshot.historyDeleteDesc"),
      confirmText: t("screenshot.historyDelete"),
      danger: true,
      onConfirm: () => void performDelete(entry),
    });
  };

  const performClear = async () => {
    const old = entries;
    try {
      await clearHistory();
      old.forEach((entry) => forgetHistoryImageUrl(entry.id));
      setPreview(null);
      toast(t("screenshot.historyCleared"), "ok");
      await reload();
    } catch (err) {
      console.error("[screenshot] 清空历史截图失败", err);
      toast(String(err), "err");
    }
  };

  const handleClear = () => {
    setConfirmRequest({
      title: t("screenshot.historyClearTitle"),
      desc: t("screenshot.historyClearDesc"),
      confirmText: t("screenshot.historyClear"),
      danger: true,
      onConfirm: () => void performClear(),
    });
  };

  return (
    <div className="h-full overflow-y-auto p-4 md:p-6">
      <div className="mx-auto max-w-5xl space-y-4">
        <header className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="w-8 h-8 rounded-card flex items-center justify-center bg-[color-mix(in_srgb,var(--module-accent)_18%,transparent)] text-[var(--module-accent)] flex-shrink-0">
              <Scissors className="w-4 h-4" />
            </span>
            <div className="min-w-0">
              <h1 className="text-title font-bold text-white">{t("screenshot.title")}</h1>
              <p className="text-tiny text-slate-500 truncate">{t("screenshot.hotkeyHint")}</p>
            </div>
          </div>
          <SharedButton
            variant="primary"
            className="inline-flex items-center gap-1.5"
            disabled={starting}
            onClick={() => void handleStart()}
          >
            <Scissors className="w-4 h-4" />
            {starting ? t("screenshot.loading") : t("screenshot.startCapture")}
            {hotkey && (
              <kbd className="ml-1 rounded bg-black/25 px-1.5 py-0.5 text-micro font-mono">{hotkey}</kbd>
            )}
          </SharedButton>
        </header>

        <ScreenshotSettings onHotkeyChange={setHotkey} />

        <section className="space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="min-w-0">
              <h2 className="text-body font-semibold text-slate-100">
                {t("screenshot.historyTitle")}
              </h2>
              <p className="text-tiny text-slate-500">{t("screenshot.historyHint")}</p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void reload()}
                title={t("screenshot.historyRefresh")}
                aria-label={t("screenshot.historyRefresh")}
                className="ui-icon-btn w-8 h-8"
              >
                <RefreshCw className="w-4 h-4" />
              </button>
              <SharedButton
                variant="secondary"
                className="inline-flex items-center gap-1.5"
                disabled={entries.length === 0}
                onClick={handleClear}
              >
                <Trash2 className="w-4 h-4" />
                {t("screenshot.historyClear")}
              </SharedButton>
            </div>
          </div>
          {error && (
            <p className="rounded-card border border-red-400/30 bg-red-500/10 px-3 py-2 text-tiny text-red-300 break-words">
              {error}
            </p>
          )}
          {loading ? (
            <p className="text-caption text-slate-500 py-8 text-center">
              {t("screenshot.historyLoading")}
            </p>
          ) : entries.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-2 rounded-card border border-dashed border-white/10 py-12 text-center">
              <ImageIcon className="w-8 h-8 text-slate-600" />
              <p className="text-caption text-slate-500">{t("screenshot.historyEmpty")}</p>
            </div>
          ) : (
            <ScreenshotHistoryList
              entries={entries}
              busyId={busyId}
              onPreview={setPreview}
              onCopy={(entry) => void handleCopy(entry)}
              onCopyFile={(entry) => void handleCopyFile(entry)}
              onPin={(entry) => void handlePin(entry)}
              onReveal={(entry) => void handleReveal(entry)}
              onDelete={handleDelete}
            />
          )}
        </section>
      </div>

      <ScreenshotHistoryPreview
        entry={preview}
        busy={busyId !== null}
        onClose={() => setPreview(null)}
        onCopy={(entry) => void handleCopy(entry)}
        onCopyFile={(entry) => void handleCopyFile(entry)}
        onPin={(entry) => void handlePin(entry)}
        onReveal={(entry) => void handleReveal(entry)}
        onDelete={handleDelete}
      />
      <ConfirmDialogHost request={confirmRequest} onClose={() => setConfirmRequest(null)} />
    </div>
  );
}
