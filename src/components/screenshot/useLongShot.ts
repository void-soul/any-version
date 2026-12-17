import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { Rect } from "./annotationModel";
import {
  cancelScreenshot,
  createPin,
  finishLongShot,
  getLongShotResult,
  startLongShot,
  type LongShotEvent,
  type LongShotResult,
  type ScreenshotMonitor,
} from "./api";

export interface LongShotState {
  running: boolean;
  finishing: boolean;
  frames: number;
  height: number;
  result: LongShotResult | null;
  error: string;
  start: () => void;
  finish: () => void;
  cancel: () => void;
}

/** 手动滚动长截图：启动捕捉、监听进度事件、完成时取回拼接结果，取消时关闭浮层并终止后端。 */
export function useLongShot(monitor: ScreenshotMonitor, crop: Rect): LongShotState {
  const [running, setRunning] = useState(false);
  const [finishing, setFinishing] = useState(false);
  const [frames, setFrames] = useState(0);
  const [height, setHeight] = useState(0);
  const [result, setResult] = useState<LongShotResult | null>(null);
  const [error, setError] = useState("");
  const pinX = monitor.x + Math.round(crop.x);
  const pinY = monitor.y + Math.round(crop.y);

  useEffect(() => {
    let disposed = false;
    let off: (() => void) | null = null;
    void listen<LongShotEvent>("screenshot-longshot-event", (event) => {
      if (disposed) return;
      const payload = event.payload;
      if (payload.phase === "started" || payload.phase === "progress") {
        setRunning(true);
        setFrames(payload.frames);
        setHeight(payload.height);
        setError("");
      } else if (payload.phase === "done") {
        void (async () => {
          let res: LongShotResult;
          try {
            res = await getLongShotResult();
          } catch (err) {
            if (disposed) return;
            setRunning(false);
            setFinishing(false);
            setError(String(err));
            return;
          }
          if (disposed) return;
          try {
            await createPin({
              pngBase64: res.pngBase64,
              x: pinX,
              y: pinY,
              width: Math.max(1, Math.round(res.width)),
              height: Math.max(1, Math.round(res.height)),
            });
          } catch (err) {
            if (disposed) return;
            setRunning(false);
            setFinishing(false);
            setResult(res);
            setError(String(err));
            return;
          }
          if (disposed) return;
          try {
            await cancelScreenshot();
          } catch (err) {
            console.warn("[screenshot] 自动贴图后关闭截图浮层失败", err);
          }
          if (disposed) return;
          setRunning(false);
          setFinishing(false);
          setError("");
        })();
      } else if (payload.phase === "error") {
        setRunning(false);
        setFinishing(false);
        setError(payload.message || "长截图失败");
      }
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else off = unlisten;
      })
      .catch((err) => console.warn("[screenshot] 监听长截图事件失败", err));
    return () => {
      disposed = true;
      if (off) off();
    };
  }, [pinX, pinY]);

  const start = useCallback(() => {
    setError("");
    setFrames(0);
    setFinishing(false);
    setHeight(Math.max(1, Math.round(crop.height)));
    setRunning(true);
    const x = Math.max(0, Math.round(crop.x));
    const y = Math.max(0, Math.round(crop.y));
    const width = Math.max(1, Math.round(crop.width));
    const heightValue = Math.max(1, Math.round(crop.height));
    void startLongShot(monitor.index, x, y, width, heightValue).catch((err) => {
      setRunning(false);
      setError(String(err));
    });
  }, [monitor.index, crop.x, crop.y, crop.width, crop.height]);

  const finish = useCallback(() => {
    setFinishing(true);
    void finishLongShot().catch((err) => {
      setFinishing(false);
      setError(String(err));
    });
  }, []);

  const cancel = useCallback(() => {
    void cancelScreenshot().catch((err) => console.warn("[screenshot] 取消长截图失败", err));
  }, []);

  return { running, finishing, frames, height, result, error, start, finish, cancel };
}
