import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { loadAppSettings, patchAppSettings } from "../../services/appSettings";
import {
  cancelScreenshot,
  copyImageToClipboard,
  createPin,
  getDataDir,
  getRecordingStatus,
  saveImageToFile,
  type VideoExportRequest,
} from "./api";
import {
  defaultScreenshotDir,
  defaultScreenshotFileName,
  joinPath,
  parentDirectoryOf,
} from "./savePath";

export interface PinRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ImagePayload {
  pngBase64: string;
  video?: VideoExportRequest;
}

export interface ImageActions {
  busy: boolean;
  status: string;
  /** 导出带标注视频时的进度 0..1；非视频导出为 null。 */
  progress: number | null;
  setStatus: (value: string) => void;
  /** 复制图像（PNG + CF_DIB）；录像模式下导出带标注视频文件。 */
  copy: () => Promise<void>;
  /** 复制文件：写入临时 PNG 文件并以文件形式（CF_HDROP）入剪贴板。 */
  copyFile: () => Promise<void>;
  /** 保存到默认保存目录（或覆盖录像原文件）。 */
  save: () => Promise<void>;
  /** 另存为：弹出保存对话框，保存成功后把所选目录记为默认保存目录。 */
  saveAs: () => Promise<void>;
  pin: () => Promise<void>;
}

type CloseAfter = { copy: boolean; save: boolean };

// 截图浮层是独立窗口：设置按窗口缓存一次，避免每次复制/保存都跨进程读设置。
let closeAfterPrefs: Promise<CloseAfter> | null = null;

function loadCloseAfterPrefs(): Promise<CloseAfter> {
  if (!closeAfterPrefs) {
    closeAfterPrefs = loadAppSettings()
      .then((settings) => ({
        copy: settings.screenshotCloseAfterCopy === true,
        save: settings.screenshotCloseAfterSave === true,
      }))
      .catch((err) => {
        closeAfterPrefs = null;
        console.warn("[screenshot] 读取复制/保存后关闭设置失败", err);
        return { copy: false, save: false };
      });
  }
  return closeAfterPrefs;
}

async function pickSaveTarget(t: TFunction): Promise<string | null> {
  const { save } = await import("@tauri-apps/plugin-dialog");
  const settings = await loadAppSettings();
  let dir = (settings.screenshotSaveDir ?? "").trim();
  if (!dir) {
    try {
      dir = defaultScreenshotDir(await getDataDir());
    } catch (err) {
      console.warn("[screenshot] 读取数据目录失败，另存为使用系统默认目录", err);
    }
  }
  const selected = await save({
    title: t("screenshot.saveAsTitle"),
    defaultPath: joinPath(dir, defaultScreenshotFileName()),
    filters: [{ name: "PNG", extensions: ["png"] }],
  });
  return typeof selected === "string" ? selected : null;
}

/** 另存为成功后把所选文件的父目录写回用户设置（只改设置，不动历史缓存）。 */
async function rememberSaveDir(savedPath: string): Promise<void> {
  const parent = parentDirectoryOf(savedPath);
  if (!parent) return;
  try {
    const settings = await loadAppSettings();
    if ((settings.screenshotSaveDir ?? "").trim() === parent) return;
    await patchAppSettings({ screenshotSaveDir: parent });
  } catch (err) {
    console.warn("[screenshot] 更新默认保存目录失败", err);
  }
}

/** 截图结果输出动作：写剪贴板 / 保存文件 / 贴图；按设置决定成功后是否关闭浮层。 */
export function useImageActions(
  getPayload: () => string | ImagePayload,
  pinRect: PinRect,
): ImageActions {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [progress, setProgress] = useState<number | null>(null);

  // 预取「复制/保存后关闭」设置，复制/保存完成时立刻生效，不额外等待一次 IPC。
  useEffect(() => {
    void loadCloseAfterPrefs();
  }, []);

  const resolvePayload = (): ImagePayload => {
    const raw = getPayload();
    return typeof raw === "string" ? { pngBase64: raw } : raw;
  };

  const trackExport = async <T,>(video: boolean, task: () => Promise<T>): Promise<T> => {
    if (!video) return task();
    setProgress(0);
    const timer = window.setInterval(() => {
      void getRecordingStatus()
        .then((state) => {
          if (state.exporting) {
            setProgress(Math.min(1, Math.max(0, state.exportProgress)));
          }
        })
        .catch((err) => console.warn("[screenshot] 读取导出进度失败", err));
    }, 100);
    try {
      return await task();
    } finally {
      window.clearInterval(timer);
      setProgress(null);
    }
  };

  const closeIfConfigured = async (action: "copy" | "save") => {
    const prefs = await loadCloseAfterPrefs();
    if (!prefs[action]) return;
    try {
      await cancelScreenshot();
    } catch (err) {
      console.warn("[screenshot] 自动关闭截图浮层失败", err);
    }
  };

  const runCopy = async (mode: "image" | "file") => {
    if (busy) return;
    setBusy(true);
    setStatus("");
    try {
      const payload = resolvePayload();
      await trackExport(Boolean(payload.video), () =>
        copyImageToClipboard(payload.pngBase64, payload.video, mode),
      );
      setStatus(
        payload.video
          ? t("screenshot.videoCopied")
          : t(mode === "file" ? "screenshot.copiedFile" : "screenshot.copied"),
      );
      await closeIfConfigured("copy");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    if (busy) return;
    setBusy(true);
    setStatus("");
    try {
      const payload = resolvePayload();
      const path = await trackExport(Boolean(payload.video), () =>
        saveImageToFile(payload.pngBase64, payload.video),
      );
      setStatus(t("screenshot.savedTo", { path }));
      await closeIfConfigured("save");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const saveAs = async () => {
    if (busy) return;
    const payload = resolvePayload();
    if (payload.video) return;
    setBusy(true);
    setStatus("");
    try {
      const target = await pickSaveTarget(t);
      if (!target) return;
      const path = await saveImageToFile(payload.pngBase64, null, target);
      setStatus(t("screenshot.savedTo", { path }));
      await rememberSaveDir(path);
      await closeIfConfigured("save");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const pin = async () => {
    if (busy) return;
    setBusy(true);
    setStatus("");
    try {
      const payload = resolvePayload();
      await createPin({
        pngBase64: payload.pngBase64,
        x: pinRect.x,
        y: pinRect.y,
        width: Math.max(1, Math.round(pinRect.width)),
        height: Math.max(1, Math.round(pinRect.height)),
      });
      setStatus(t("screenshot.pinned"));
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  return {
    busy,
    status,
    progress,
    setStatus,
    copy: () => runCopy("image"),
    copyFile: () => runCopy("file"),
    save,
    saveAs,
    pin,
  };
}
