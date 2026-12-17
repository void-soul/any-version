import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Rect } from "./annotationModel";
import {
  cancelScreenshot,
  getFrameBlob,
  getSessionInfo,
  onSessionReady,
  reportOverlayReady,
  type ScreenshotMonitor,
  type ScreenshotSessionInfo,
} from "./api";
import AnnotateView from "./AnnotateView";
import SelectView from "./SelectView";

const quietCancel = () => {
  void cancelScreenshot().catch((err) => console.warn("[screenshot] 关闭浮层失败", err));
};

/** 截图浮层入口：加载冻结帧 → 选择区域 → 进入标注。 */
export default function ScreenshotOverlay() {
  const { t } = useTranslation();
  const monitorIndex = Number(new URLSearchParams(window.location.search).get("monitor") ?? "0");
  const [info, setInfo] = useState<ScreenshotSessionInfo | null>(null);
  const [monitor, setMonitor] = useState<ScreenshotMonitor | null>(null);
  const [bg, setBg] = useState<ImageBitmap | null>(null);
  const [crop, setCrop] = useState<Rect | null>(null);
  const [error, setError] = useState("");
  const [uiScale, setUiScale] = useState(() => window.devicePixelRatio || 1);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";
    document.body.style.margin = "0";
  }, []);

  useEffect(() => {
    let disposed = false;
    let bitmap: ImageBitmap | null = null;
    let unlisten: (() => void) | null = null;
    let wakeWait: (() => void) | null = null;

    const wake = () => {
      const resolve = wakeWait;
      wakeWait = null;
      resolve?.();
    };
    const sleepOrWake = (ms: number) =>
      new Promise<void>((resolve) => {
        let settled = false;
        let timer = 0;
        const done = () => {
          if (settled) return;
          settled = true;
          window.clearTimeout(timer);
          if (wakeWait === done) wakeWait = null;
          resolve();
        };
        timer = window.setTimeout(done, ms);
        wakeWait = done;
      });
    const onVisibility = () => {
      if (document.visibilityState === "visible") wake();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("focus", wake);
    void onSessionReady(wake)
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => console.warn("[screenshot] 监听会话就绪事件失败", err));

    (async () => {
      try {
        // 浮层窗口与抓屏并行创建：页面先加载完成后等待后端会话就绪。
        // 不能只靠 setTimeout 轮询：隐藏窗口的定时器会被 WebView 节流，
        // 这里用会话就绪事件 / 窗口可见 / 焦点事件唤醒，低频轮询仅作兜底。
        let session: ScreenshotSessionInfo | null = null;
        for (let attempt = 0; session === null; attempt += 1) {
          if (disposed) return;
          try {
            session = await getSessionInfo();
          } catch (err) {
            if (disposed) return;
            if (attempt >= 200) throw err;
            await sleepOrWake(100);
          }
        }
        if (disposed) return;
        const target = session.monitors.find((m) => m.index === monitorIndex);
        if (!target) throw new Error("未找到对应的显示器");
        const fetchStarted = performance.now();
        const blob = await getFrameBlob(monitorIndex);
        const fetchDone = performance.now();
        if (disposed) return;
        bitmap = await createImageBitmap(blob);
        const decodeDone = performance.now();
        if (disposed) {
          bitmap.close();
          return;
        }
        setInfo(session);
        setMonitor(target);
        setBg(bitmap);
        const ratio = window.innerWidth > 0 ? target.width / window.innerWidth : window.devicePixelRatio || 1;
        setUiScale(ratio > 0 ? ratio : 1);
        // 等两帧确保画布完成首帧绘制后再上报耗时，便于定位日志与体感的差额。
        window.requestAnimationFrame(() =>
          window.requestAnimationFrame(() => {
            void reportOverlayReady(
              monitorIndex,
              performance.now(),
              fetchDone - fetchStarted,
              decodeDone - fetchDone,
            ).catch((err) => console.warn("[screenshot] 上报浮层就绪耗时失败", err));
          }),
        );
      } catch (err) {
        if (!disposed) setError(String(err));
      }
    })();
    return () => {
      disposed = true;
      unlisten?.();
      wake();
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("focus", wake);
      bitmap?.close();
    };
  }, [monitorIndex]);

  useEffect(() => {
    if (bg) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        quietCancel();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [bg]);

  if (error) {
    return (
      <div className="fixed inset-0 flex items-center justify-center bg-slate-950/80 text-slate-200">
        <div className="rounded-lg border border-red-400/30 bg-slate-900/95 px-4 py-3 text-caption space-y-2 max-w-md">
          <p className="text-red-300 break-words">{error}</p>
          <button
            type="button"
            onClick={quietCancel}
            className="rounded-md bg-sky-500 px-3 py-1 text-white cursor-pointer"
          >
            {t("screenshot.cancel")}
          </button>
        </div>
      </div>
    );
  }

  if (!info || !monitor || !bg) {
    return (
      <div className="fixed inset-0 flex items-center justify-center bg-slate-950/40 text-caption text-slate-200">
        {t("screenshot.loading")}
      </div>
    );
  }

  if (crop) {
    return <AnnotateView monitor={monitor} bg={bg} crop={crop} uiScale={uiScale} />;
  }

  return (
    <SelectView
      monitor={monitor}
      bg={bg}
      info={info}
      onConfirm={setCrop}
      onCancel={quietCancel}
    />
  );
}
