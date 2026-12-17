import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  copyImageToClipboard,
  createPin,
  getRecordingStatus,
  saveImageToFile,
  type VideoExportRequest,
} from "./api";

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
  copy: () => Promise<void>;
  save: () => Promise<void>;
  pin: () => Promise<void>;
}

/** 截图结果输出动作：写剪贴板 / 保存文件 / 贴图，成功后保留浮层并显示状态提示。 */
export function useImageActions(
  getPayload: () => string | ImagePayload,
  pinRect: PinRect,
): ImageActions {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [progress, setProgress] = useState<number | null>(null);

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

  const copy = async () => {
    if (busy) return;
    setBusy(true);
    setStatus("");
    try {
      const payload = resolvePayload();
      await trackExport(Boolean(payload.video), () =>
        copyImageToClipboard(payload.pngBase64, payload.video),
      );
      setStatus(payload.video ? t("screenshot.videoCopied") : t("screenshot.copied"));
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

  return { busy, status, progress, setStatus, copy, save, pin };
}
