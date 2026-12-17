import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getPinBlob, type RecordingReadyEvent } from "./api";
import type { Rect } from "./annotationModel";

export interface RecordedPlayback {
  /** 与显示器同尺寸的离屏画布：底层冻结帧 + 选区位置按当前视频帧重绘。 */
  liveBg: HTMLCanvasElement | null;
  /** 每更新一帧自增，驱动标注画布重绘。 */
  revision: number;
  /** 回放失败原因（加载 / 解码 / 自动播放失败）。 */
  error: string;
}

/**
 * 录像编辑模式：在隐藏画布上循环回放已保存的 MP4 / GIF，供标注画布与导出取样。
 * 返回的 `liveBg` 会作为标注画布的底图传入，马赛克取样也能取到当前视频帧。
 */
export function useRecordedPlayback(
  recorded: RecordingReadyEvent | null,
  monitor: { width: number; height: number },
  crop: Rect,
  bg: ImageBitmap,
): RecordedPlayback {
  const { t } = useTranslation();
  const [liveBg, setLiveBg] = useState<HTMLCanvasElement | null>(null);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!recorded) {
      setLiveBg(null);
      setError("");
      return;
    }
    setError("");
    let disposed = false;
    const canvas = document.createElement("canvas");
    canvas.width = monitor.width;
    canvas.height = monitor.height;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      setError(t("screenshot.recordingPlaybackFailed"));
      return;
    }
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(bg, 0, 0, monitor.width, monitor.height);
    ctx.imageSmoothingEnabled = true;
    setLiveBg(canvas);
    let url = "";
    let video: HTMLVideoElement | null = null;
    let timer = 0;
    let raf = 0;
    let rvfcHandle: number | null = null;
    const paint = (source: CanvasImageSource) => {
      if (disposed) return;
      ctx.drawImage(source, crop.x, crop.y, crop.width, crop.height);
      setRevision((value) => value + 1);
    };
    const mime = recorded.format === "gif" ? "image/gif" : "video/mp4";
    void getPinBlob(recorded.mediaId, mime)
      .then((blob) => {
        if (disposed) return;
        url = URL.createObjectURL(blob);
        if (recorded.format === "gif") {
          const img = new Image();
          img.onload = () => {
            if (disposed) return;
            paint(img);
            timer = window.setInterval(() => paint(img), 100);
          };
          img.onerror = () => {
            if (!disposed) setError(t("screenshot.recordingPlaybackFailed"));
          };
          img.src = url;
          return;
        }
        const el = document.createElement("video");
        video = el;
        el.muted = true;
        el.loop = true;
        el.playsInline = true;
        el.autoplay = true;
        const schedule = () => {
          if (disposed) return;
          const rvfc = (
            el as HTMLVideoElement & {
              requestVideoFrameCallback?: (cb: () => void) => number;
            }
          ).requestVideoFrameCallback;
          if (rvfc) rvfcHandle = rvfc.call(el, onFrame);
          else raf = window.requestAnimationFrame(onFrame);
        };
        const onFrame = () => {
          if (disposed) return;
          if (el.readyState >= 2) paint(el);
          schedule();
        };
        el.addEventListener(
          "loadeddata",
          () => {
            if (disposed) return;
            void el.play().catch((err) => {
              if (disposed) return;
              console.warn("[screenshot] 回放录像失败", err);
              setError(t("screenshot.recordingPlaybackFailed"));
            });
            schedule();
          },
          { once: true },
        );
        el.src = url;
      })
      .catch((err) => {
        if (!disposed) setError(String(err));
      });
    return () => {
      disposed = true;
      if (timer) window.clearInterval(timer);
      if (raf) window.cancelAnimationFrame(raf);
      if (video) {
        const rvfc = (
          video as HTMLVideoElement & { cancelVideoFrameCallback?: (handle: number) => void }
        ).cancelVideoFrameCallback;
        if (rvfc && rvfcHandle !== null) rvfc.call(video, rvfcHandle);
        video.pause();
        video.removeAttribute("src");
        video.load();
      }
      if (url) URL.revokeObjectURL(url);
    };
  }, [recorded, monitor.width, monitor.height, bg, crop.x, crop.y, crop.width, crop.height, t]);

  return { liveBg, revision, error };
}
