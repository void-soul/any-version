import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize, PhysicalPosition } from "@tauri-apps/api/dpi";
import { openDevtools } from "../shared/contextMenu";
import {
  closePin,
  getPinBlob,
  onPinAction,
  onPinUpdated,
  openPinEdit,
  showPinMenu,
} from "./api";
import {
  anchoredZoomPosition,
  centeredResizePosition,
  clampPinZoom,
  nextPinZoom,
  zoomPercent,
  zoomScaleFromWidth,
  zoomedSize,
} from "./pinGeometry";

/** 贴图窗口：置顶显示图片；拖动移动、滚轮以光标为锚点缩放、双击关闭、右键菜单（编辑/反转/透明度/恢复大小/关闭）。 */
export default function ScreenshotPin() {
  const { t } = useTranslation();
  const id = Number(new URLSearchParams(window.location.search).get("id") ?? "0");
  const mediaFormat = new URLSearchParams(window.location.search).get("media");
  const isVideo = mediaFormat === "mp4";
  const isMedia = isVideo || mediaFormat === "gif";
  const [src, setSrc] = useState("");
  const [error, setError] = useState("");
  const [natural, setNatural] = useState<{ width: number; height: number } | null>(null);
  const [scale, setScale] = useState(1);
  const [invert, setInvert] = useState(false);
  const [opacity, setOpacity] = useState(100);
  const [zoomTag, setZoomTag] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const naturalRef = useRef<{ width: number; height: number } | null>(null);
  const scaleRef = useRef(1);
  const initialScaleRef = useRef(1);
  const physicalSizeRef = useRef({
    width: Math.max(1, Math.round(window.innerWidth * (window.devicePixelRatio || 1))),
    height: Math.max(1, Math.round(window.innerHeight * (window.devicePixelRatio || 1))),
  });
  const zoomQueueRef = useRef<Promise<void>>(Promise.resolve());
  const tagTimerRef = useRef<number | null>(null);
  const dragRef = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  const invertRef = useRef(false);
  const opacityRef = useRef(100);
  const actionHandlerRef = useRef<(action: string) => void>(() => {});
  invertRef.current = invert;
  opacityRef.current = opacity;

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";
    document.body.style.margin = "0";
    return () => {
      if (tagTimerRef.current !== null) window.clearTimeout(tagTimerRef.current);
    };
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void closePin(id).catch((err) => console.error("[screenshot] 关闭贴图失败", err));
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [id]);

  useEffect(() => {
    let disposed = false;
    let url: string | null = null;
    (async () => {
      try {
        const mime =
          mediaFormat === "gif" ? "image/gif" : mediaFormat === "mp4" ? "video/mp4" : "image/png";
        const blob = await getPinBlob(id, mime);
        if (disposed) return;
        const dpr = window.devicePixelRatio || 1;
        const physW = Math.max(1, Math.round(window.innerWidth * dpr));
        const physH = Math.max(1, Math.round(window.innerHeight * dpr));
        physicalSizeRef.current = { width: physW, height: physH };
        let dims: { width: number; height: number };
        if (isMedia) {
          // 录制贴图以创建时的选区物理尺寸为 100% 基准，缩放围绕该尺寸进行。
          dims = { width: physW, height: physH };
        } else {
          const bitmap = await createImageBitmap(blob);
          dims = { width: Math.max(1, bitmap.width), height: Math.max(1, bitmap.height) };
          bitmap.close();
        }
        if (disposed) return;
        url = URL.createObjectURL(blob);
        const firstLoad = naturalRef.current === null;
        naturalRef.current = dims;
        const nextScale = zoomScaleFromWidth(physW, dims.width);
        if (firstLoad) initialScaleRef.current = nextScale;
        scaleRef.current = nextScale;
        setNatural(dims);
        setScale(nextScale);
        setSrc(url);
        setError("");
      } catch (err) {
        if (!disposed) setError(String(err));
      }
    })();
    return () => {
      disposed = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [id, reloadToken, isMedia, mediaFormat]);

  useEffect(() => {
    const video = videoRef.current;
    if (!isVideo || !src || !video) return;
    video.muted = true;
    void video.play().catch((err) => console.warn("[screenshot] 录制贴图自动播放失败", err));
  }, [isVideo, src]);

  const closeSelf = () => {
    void closePin(id).catch((err) => console.error("[screenshot] 关闭贴图失败", err));
  };

  const showZoomTag = () => {
    setZoomTag(true);
    if (tagTimerRef.current !== null) window.clearTimeout(tagTimerRef.current);
    tagTimerRef.current = window.setTimeout(() => setZoomTag(false), 800);
  };

  const resetPreviewSize = () => {
    const nat = naturalRef.current;
    if (!nat) return;
    const dpr = window.devicePixelRatio || 1;
    const next = clampPinZoom(initialScaleRef.current);
    scaleRef.current = next;
    setScale(next);
    showZoomTag();
    zoomQueueRef.current = zoomQueueRef.current.then(async () => {
      const win = getCurrentWindow();
      const currentSize = physicalSizeRef.current;
      const nextSize = zoomedSize(nat, next);
      let pos = { x: 0, y: 0 };
      try {
        const outer = await win.outerPosition();
        pos = { x: outer.x, y: outer.y };
      } catch (err) {
        console.error("[screenshot] 读取贴图位置失败", err);
      }
      const nextPos = centeredResizePosition(pos, currentSize, nextSize);
      physicalSizeRef.current = nextSize;
      try {
        await win.setSize(new LogicalSize(Math.max(1, nextSize.width / dpr), Math.max(1, nextSize.height / dpr)));
        await win.setPosition(new PhysicalPosition(nextPos.x, nextPos.y));
      } catch (err) {
        console.error("[screenshot] 恢复贴图尺寸失败", err);
      }
    });
  };

  useEffect(() => {
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      const nat = naturalRef.current;
      if (!nat) return;
      const next = nextPinZoom(scaleRef.current, event.deltaY);
      if (next === scaleRef.current) return;
      const dpr = window.devicePixelRatio || 1;
      const pointer = { x: event.clientX * dpr, y: event.clientY * dpr };
      scaleRef.current = next;
      setScale(next);
      showZoomTag();
      // 串行执行窗口尺寸/位置调整，避免连续滚轮事件读到旧的窗口位置导致漂移。
      zoomQueueRef.current = zoomQueueRef.current.then(async () => {
        const win = getCurrentWindow();
        const currentSize = physicalSizeRef.current;
        const nextSize = zoomedSize(nat, next);
        let pos = { x: 0, y: 0 };
        try {
          const outer = await win.outerPosition();
          pos = { x: outer.x, y: outer.y };
        } catch (err) {
          console.error("[screenshot] 读取贴图位置失败", err);
        }
        const nextPos = anchoredZoomPosition(pos, currentSize, pointer, nextSize);
        physicalSizeRef.current = nextSize;
        try {
          await win.setSize(new LogicalSize(Math.max(1, nextSize.width / dpr), Math.max(1, nextSize.height / dpr)));
          await win.setPosition(new PhysicalPosition(nextPos.x, nextPos.y));
        } catch (err) {
          console.error("[screenshot] 调整贴图尺寸失败", err);
        }
      });
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlistenAction: (() => void) | null = null;
    let unlistenUpdated: (() => void) | null = null;
    void onPinAction((action) => actionHandlerRef.current(action))
      .then((fn) => {
        if (disposed) fn();
        else unlistenAction = fn;
      })
      .catch((err) => console.warn("[screenshot] 监听贴图菜单事件失败", err));
    void onPinUpdated(() => {
      setInvert(false);
      setReloadToken((value) => value + 1);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenUpdated = fn;
      })
      .catch((err) => console.warn("[screenshot] 监听贴图更新事件失败", err));
    return () => {
      disposed = true;
      unlistenAction?.();
      unlistenUpdated?.();
    };
  }, [id]);

  actionHandlerRef.current = (action) => {
    if (action === "edit") {
      void openPinEdit(id, invertRef.current).catch((err) =>
        console.error("[screenshot] 打开贴图编辑窗口失败", err),
      );
      return;
    }
    if (action === "invert") {
      setInvert((value) => !value);
      return;
    }
    if (action.startsWith("opacity:")) {
      const value = Number(action.slice("opacity:".length));
      if (Number.isFinite(value) && value >= 20 && value <= 100) setOpacity(Math.round(value));
      return;
    }
    if (action === "reset") {
      resetPreviewSize();
      return;
    }
    if (action === "devtools") {
      openDevtools();
      return;
    }
    if (action === "close") closeSelf();
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    dragRef.current = { x: event.clientX, y: event.clientY, dragging: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.dragging) return;
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) <= 3) return;
    drag.dragging = true;
    void getCurrentWindow()
      .startDragging()
      .catch((err) => console.error("[screenshot] 拖动贴图失败", err));
  };

  const handlePointerUp = () => {
    dragRef.current = null;
  };

  const handleContextMenu = (event: React.MouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    void showPinMenu(
      id,
      {
        edit: t("screenshot.pinEditTitle"),
        invert: t("screenshot.pinInvert"),
        opacity: t("screenshot.pinOpacity"),
        resetSize: t("screenshot.pinResetSize"),
        openFolder: t("screenshot.pinOpenFolder"),
        devtools: t("contextMenu.devtools"),
        close: t("screenshot.pinClose"),
      },
      invertRef.current,
      opacityRef.current,
    ).catch((err) => console.error("[screenshot] 弹出贴图菜单失败", err));
  };

  if (error) {
    return (
      <div
        className="w-screen h-screen flex items-center justify-center bg-slate-900/90 text-caption text-red-300 p-2 text-center select-none"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        title={error}
      >
        {error}
      </div>
    );
  }

  return (
    <div
      className="w-screen h-screen overflow-hidden select-none relative"
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onDoubleClick={closeSelf}
      onContextMenu={handleContextMenu}
      style={{ background: "transparent" }}
    >
      {src && natural &&
        (isVideo ? (
          <video
            ref={videoRef}
            src={src}
            autoPlay
            loop
            muted
            playsInline
            style={{
              width: "100%",
              height: "100%",
              display: "block",
              objectFit: "fill",
              pointerEvents: "none",
              userSelect: "none",
            }}
          />
        ) : (
          <img
            src={src}
            alt=""
            draggable={false}
            style={{
              width: "100%",
              height: "100%",
              display: "block",
              userSelect: "none",
              opacity: opacity / 100,
              filter: invert ? "invert(1)" : undefined,
            }}
          />
        ))}
      {zoomTag && (
        <div className="pointer-events-none absolute bottom-1.5 right-1.5 rounded-md bg-black/70 px-1.5 py-0.5 text-caption text-white select-none">
          {zoomPercent(scale)}%
        </div>
      )}
    </div>
  );
}
