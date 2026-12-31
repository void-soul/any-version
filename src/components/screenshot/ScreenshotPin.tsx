import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { currentMonitor, getCurrentWindow } from "@tauri-apps/api/window";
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
  anchoredZoomPan,
  capPinWindowSize,
  clampPinPan,
  clampPinZoom,
  centeredResizePosition,
  nextPinZoom,
  zoomPercent,
  zoomScaleFromWidth,
  zoomedSize,
} from "./pinGeometry";

interface WorkBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

async function readWorkBounds(dpr: number): Promise<WorkBounds> {
  try {
    const monitor = await currentMonitor();
    if (monitor?.workArea && monitor.workArea.size.width > 0 && monitor.workArea.size.height > 0) {
      return {
        x: monitor.workArea.position.x,
        y: monitor.workArea.position.y,
        width: monitor.workArea.size.width,
        height: monitor.workArea.size.height,
      };
    }
  } catch (err) {
    console.warn("[screenshot] 读取显示器工作区失败", err);
  }
  return {
    x: 0,
    y: 0,
    width: Math.max(1, Math.round(window.screen.availWidth * dpr)),
    height: Math.max(1, Math.round(window.screen.availHeight * dpr)),
  };
}

function clampWindowPosition(
  pos: { x: number; y: number },
  size: { width: number; height: number },
  work: WorkBounds,
): { x: number; y: number } {
  const maxX = Math.max(work.x, work.x + work.width - size.width);
  const maxY = Math.max(work.y, work.y + work.height - size.height);
  return {
    x: Math.min(Math.max(pos.x, work.x), maxX),
    y: Math.min(Math.max(pos.y, work.y), maxY),
  };
}

/** 贴图窗口：置顶显示图片；拖动移动、滚轮以光标为锚点缩放、双击关闭、右键菜单（编辑/反转/透明度/恢复大小/关闭）。内容超出工作区时窗口封顶并支持拖动内容平移（按住 Alt 拖动仍移动窗口）。 */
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
  const [pan, setPan] = useState({ x: 0, y: 0 });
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
  const contentSizeRef = useRef({ ...physicalSizeRef.current });
  const panRef = useRef({ x: 0, y: 0 });
  const panningRef = useRef<{ x: number; y: number; panX: number; panY: number } | null>(null);
  const zoomQueueRef = useRef<Promise<void>>(Promise.resolve());
  const tagTimerRef = useRef<number | null>(null);
  const dragRef = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  const invertRef = useRef(false);
  const opacityRef = useRef(100);
  const actionHandlerRef = useRef<(action: string) => void>(() => {});
  invertRef.current = invert;
  opacityRef.current = opacity;

  const applyPan = (next: { x: number; y: number }) => {
    panRef.current = next;
    setPan(next);
  };

  const isOverflowing = () => {
    const content = contentSizeRef.current;
    const view = physicalSizeRef.current;
    return content.width > view.width || content.height > view.height;
  };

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
        contentSizeRef.current = zoomedSize(dims, nextScale);
        applyPan({ x: 0, y: 0 });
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
      const content = zoomedSize(nat, next);
      const work = await readWorkBounds(dpr);
      const view = capPinWindowSize(content, work);
      const currentSize = physicalSizeRef.current;
      let pos = { x: work.x, y: work.y };
      try {
        const outer = await win.outerPosition();
        pos = clampWindowPosition(
          centeredResizePosition({ x: outer.x, y: outer.y }, currentSize, view),
          view,
          work,
        );
      } catch (err) {
        console.error("[screenshot] 读取贴图位置失败", err);
      }
      contentSizeRef.current = content;
      physicalSizeRef.current = view;
      applyPan({ x: 0, y: 0 });
      try {
        await win.setSize(
          new LogicalSize(Math.max(1, view.width / dpr), Math.max(1, view.height / dpr)),
        );
        await win.setPosition(new PhysicalPosition(pos.x, pos.y));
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
      const client = { x: event.clientX, y: event.clientY };
      scaleRef.current = next;
      setScale(next);
      showZoomTag();
      // 串行执行窗口尺寸/位置/平移调整，避免连续滚轮事件读到旧的窗口状态导致漂移。
      zoomQueueRef.current = zoomQueueRef.current.then(async () => {
        const win = getCurrentWindow();
        const oldView = physicalSizeRef.current;
        const oldContent = contentSizeRef.current;
        const newContent = zoomedSize(nat, next);
        const work = await readWorkBounds(dpr);
        const newView = capPinWindowSize(newContent, work);
        let oldPos = { x: oldView.width > 0 ? work.x : 0, y: work.y };
        try {
          const outer = await win.outerPosition();
          oldPos = { x: outer.x, y: outer.y };
        } catch (err) {
          console.error("[screenshot] 读取贴图位置失败", err);
        }
        const newPos = clampWindowPosition(oldPos, newView, work);
        const shift = { x: newPos.x - oldPos.x, y: newPos.y - oldPos.y };
        const pointer = { x: client.x * dpr - shift.x, y: client.y * dpr - shift.y };
        const nextPan = clampPinPan(
          anchoredZoomPan(panRef.current, oldContent, pointer, newContent),
          newView,
          newContent,
        );
        contentSizeRef.current = newContent;
        physicalSizeRef.current = newView;
        applyPan(nextPan);
        try {
          await win.setSize(
            new LogicalSize(Math.max(1, newView.width / dpr), Math.max(1, newView.height / dpr)),
          );
          await win.setPosition(new PhysicalPosition(newPos.x, newPos.y));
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
    if (isOverflowing() && !event.altKey) {
      panningRef.current = {
        x: event.clientX,
        y: event.clientY,
        panX: panRef.current.x,
        panY: panRef.current.y,
      };
      event.currentTarget.setPointerCapture(event.pointerId);
      return;
    }
    dragRef.current = { x: event.clientX, y: event.clientY, dragging: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const panning = panningRef.current;
    if (panning) {
      const dpr = window.devicePixelRatio || 1;
      const dx = (event.clientX - panning.x) * dpr;
      const dy = (event.clientY - panning.y) * dpr;
      applyPan(
        clampPinPan(
          { x: panning.panX + dx, y: panning.panY + dy },
          physicalSizeRef.current,
          contentSizeRef.current,
        ),
      );
      return;
    }
    const drag = dragRef.current;
    if (!drag || drag.dragging) return;
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) <= 3) return;
    drag.dragging = true;
    void getCurrentWindow()
      .startDragging()
      .catch((err) => console.error("[screenshot] 拖动贴图失败", err));
  };

  const handlePointerUp = () => {
    panningRef.current = null;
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

  const dpr = window.devicePixelRatio || 1;
  const content = natural ? zoomedSize(natural, scale) : null;
  const panStyle = `translate(${pan.x / dpr}px, ${pan.y / dpr}px)`;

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
      onPointerCancel={handlePointerUp}
      onDoubleClick={closeSelf}
      onContextMenu={handleContextMenu}
      style={{ background: "transparent", cursor: isOverflowing() ? "grab" : undefined }}
    >
      {src && natural && content && (
        <div style={{ position: "absolute", inset: 0, overflow: "hidden" }}>
          {isVideo ? (
            <video
              ref={videoRef}
              src={src}
              autoPlay
              loop
              muted
              playsInline
              style={{
                position: "absolute",
                left: 0,
                top: 0,
                width: `${content.width / dpr}px`,
                height: `${content.height / dpr}px`,
                maxWidth: "none",
                display: "block",
                transform: panStyle,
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
                position: "absolute",
                left: 0,
                top: 0,
                width: `${content.width / dpr}px`,
                height: `${content.height / dpr}px`,
                maxWidth: "none",
                display: "block",
                transform: panStyle,
                userSelect: "none",
                opacity: opacity / 100,
                filter: invert ? "invert(1)" : undefined,
              }}
            />
          )}
        </div>
      )}
      {zoomTag && (
        <div className="pointer-events-none absolute bottom-1.5 right-1.5 rounded-md bg-black/70 px-1.5 py-0.5 text-caption text-white select-none">
          {zoomPercent(scale)}%
        </div>
      )}
    </div>
  );
}
