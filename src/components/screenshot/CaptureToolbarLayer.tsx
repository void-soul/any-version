import { useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import type { Rect } from "./annotationModel";
import ScreenshotToolbar, { type ScreenshotToolbarProps } from "./ScreenshotToolbar";
import { toolbarPlacement } from "./selectionGeometry";

interface CaptureToolbarLayerProps {
  toolbar: ScreenshotToolbarProps;
  selection: Rect;
  viewport: { w: number; h: number };
}

const DEFAULT_TOOLBAR_SIZE = { width: 420, height: 84 };

/** 底部标注栏定位层：测量工具栏实际尺寸并动态贴靠选区（下方优先，空间不足翻到上方）。 */
export default function CaptureToolbarLayer({
  toolbar,
  selection,
  viewport,
}: CaptureToolbarLayerProps) {
  const layerRef = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState(DEFAULT_TOOLBAR_SIZE);

  useLayoutEffect(() => {
    const el = layerRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      const width = Math.round(rect.width);
      const height = Math.round(rect.height);
      if (width <= 0 || height <= 0) return;
      setSize((prev) =>
        prev.width === width && prev.height === height ? prev : { width, height },
      );
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const placement = toolbarPlacement(size, selection, viewport);
  const layerStyle: CSSProperties = {
    position: "fixed",
    left: placement.left,
    top: placement.top,
    width: "max-content",
    maxWidth: Math.max(240, viewport.w - 24),
  };
  const toolbarStyle: CSSProperties = {
    position: "relative",
    left: "auto",
    top: "auto",
    bottom: "auto",
    transform: "none",
    maxWidth: "100%",
  };

  return (
    <div ref={layerRef} style={layerStyle}>
      <ScreenshotToolbar {...toolbar} style={toolbarStyle} />
    </div>
  );
}
