import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openPath } from "@tauri-apps/plugin-opener";
import { Check, FolderOpen, X } from "lucide-react";
import { finishRecording, getRecordingStatus, type RecordingStatus } from "./api";

export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60)
    .toString()
    .padStart(2, "0");
  const seconds = (total % 60).toString().padStart(2, "0");
  return `${minutes}:${seconds}`;
}

export function parentDir(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index > 0 ? path.slice(0, index) : path;
}

function baseName(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index >= 0 ? path.slice(index + 1) : path;
}

/** 录制控制条：显示计时与格式，提供停止/取消；结束后展示保存结果与打开文件夹。 */
export default function RecordingBar() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<RecordingStatus | null>(null);
  const [stopping, setStopping] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [actionError, setActionError] = useState("");

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";
    document.body.style.margin = "0";
  }, []);

  useEffect(() => {
    let disposed = false;
    const tick = async () => {
      try {
        const next = await getRecordingStatus();
        if (!disposed) setStatus(next);
      } catch (err) {
        console.warn("[screenshot] 读取录制状态失败", err);
      }
    };
    void tick();
    const timer = window.setInterval(() => void tick(), 250);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, []);

  const closeWindow = () => {
    void getCurrentWindow()
      .close()
      .catch((err) => console.error("[screenshot] 关闭录制条失败", err));
  };

  const stop = () => {
    if (stopping) return;
    setStopping(true);
    setActionError("");
    void finishRecording(false).catch((err) => {
      setStopping(false);
      setActionError(String(err));
    });
  };

  const cancel = () => {
    if (cancelling) return;
    setCancelling(true);
    setActionError("");
    void finishRecording(true).catch((err) => {
      setCancelling(false);
      setActionError(String(err));
    });
  };

  const openFolder = (path: string) => {
    void openPath(parentDir(path)).catch((err) => setActionError(String(err)));
  };

  const active = status?.active ?? true;
  const resultPath = status?.resultPath ?? null;
  const statusError = status?.error ?? "";
  const encoding = stopping || (!cancelling && Boolean(status?.encoding));
  const progressPercent = Math.round(Math.min(1, Math.max(0, status?.progress ?? 0)) * 100);

  return (
    <div className="fixed inset-0 flex items-center justify-center bg-transparent select-none">
      <div className="flex h-full w-full items-center gap-2 rounded-lg border border-white/15 bg-slate-900/95 px-2.5 text-slate-100 shadow-xl">
        {active ? (
          <>
            <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-red-500 animate-pulse" />
            <span className="rounded bg-white/10 px-1 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-slate-200">
              {(status?.format || "mp4").toUpperCase()}
            </span>
            <span className="font-mono text-[13px] tabular-nums">{formatElapsed(status?.elapsedMs ?? 0)}</span>
            <span className="flex-1" />
            {cancelling ? (
              <span className="truncate text-[11px] text-slate-300">{t("screenshot.cancel")}</span>
            ) : encoding ? (
              <div className="flex min-w-0 flex-1 flex-col items-end gap-1">
                <span className="truncate text-[10px] text-slate-300">
                  {`${t("screenshot.recordingEncoding")} ${progressPercent}%`}
                </span>
                <div className="h-1.5 w-full max-w-[150px] overflow-hidden rounded-full bg-white/15">
                  <div
                    className="h-full rounded-full bg-sky-400 transition-[width] duration-150"
                    style={{ width: `${progressPercent}%` }}
                  />
                </div>
              </div>
            ) : (
              <>
                <button
                  type="button"
                  title={t("screenshot.recordingStop")}
                  aria-label={t("screenshot.recordingStop")}
                  onClick={stop}
                  className="flex h-6 w-6 items-center justify-center rounded-md hover:bg-white/10 cursor-pointer"
                >
                  <span className="h-3.5 w-3.5 rounded-sm bg-red-500" />
                </button>
                <button
                  type="button"
                  title={t("screenshot.recordingCancel")}
                  aria-label={t("screenshot.recordingCancel")}
                  onClick={cancel}
                  className="rounded-md p-1 text-slate-300 hover:bg-white/10 hover:text-white cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </>
            )}
          </>
        ) : resultPath ? (
          <>
            <Check className="h-4 w-4 shrink-0 text-emerald-400" />
            <div className="min-w-0 flex-1" title={resultPath}>
              <div className="truncate text-[12px] text-slate-100">
                {t("screenshot.recordingSaved", { name: baseName(resultPath) })}
              </div>
              {status?.limitReached && (
                <div className="truncate text-[10px] text-amber-300">{t("screenshot.recordingLimitReached")}</div>
              )}
            </div>
            <button
              type="button"
              title={t("screenshot.recordingOpenFolder")}
              aria-label={t("screenshot.recordingOpenFolder")}
              onClick={() => openFolder(resultPath)}
              className="rounded-md p-1.5 text-sky-300 hover:bg-white/10 cursor-pointer"
            >
              <FolderOpen className="h-4 w-4" />
            </button>
            <button
              type="button"
              title={t("screenshot.close")}
              aria-label={t("screenshot.close")}
              onClick={closeWindow}
              className="rounded-md p-1.5 text-slate-300 hover:bg-white/10 cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </>
        ) : (
          <>
            <span className="min-w-0 flex-1 truncate text-[11px] text-red-300" title={statusError || actionError}>
              {statusError || actionError || t("screenshot.recordingStarting")}
            </span>
            {statusError && (
              <button
                type="button"
                title={t("screenshot.close")}
                aria-label={t("screenshot.close")}
                onClick={closeWindow}
                className="rounded-md p-1.5 text-slate-300 hover:bg-white/10 cursor-pointer"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </>
        )}
      </div>
    </div>
  );
}
