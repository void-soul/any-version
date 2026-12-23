import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import type { Rect } from "./annotationModel";
import ScreenshotToolbar, { type ScreenshotToolbarProps } from "./ScreenshotToolbar";
import { barsPlacement, type BarSize } from "./selectionGeometry";

interface SelectionBarsLayerProps {
  topBar: ReactNode | null;
  toolbar: ScreenshotToolbarProps;
  selection: Rect;
  viewport: { w: number; h: number };
}

const DEFAULT_TOP_SIZE: BarSize = { width: 540, height: 44 };
const DEFAULT_BOTTOM_SIZE: BarSize = { width: 420, height: 84 };

function useMeasuredSize(
  ref: RefObject<HTMLDivElement | null>,
  initial: BarSize,
  enabled: boolean,
): BarSize {
  const [size, setSize] = useState<BarSize>(initial);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !enabled) return;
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
  }, [ref, enabled]);

  return size;
}

/**
 * 选区「上方属性横条 + 下方标注横栏」联合定位层。
 * 统一测量两条实际尺寸后调用 barsPlacement，保证贴靠选区且两条互不重叠。
 */
export default function SelectionBarsLayer({
  topBar,
  toolbar,
  selection,
  viewport,
}: SelectionBarsLayerProps) {
  const topRef = useRef<HTMLDivElement | null>(null);
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const topSize = useMeasuredSize(topRef, DEFAULT_TOP_SIZE, topBar !== null);
  const bottomSize = useMeasuredSize(bottomRef, DEFAULT_BOTTOM_SIZE, true);

  const placement = barsPlacement(topBar ? topSize : null, bottomSize, selection, viewport);
  const maxWidth = Math.max(240, viewport.w - 24);
  const topStyle: CSSProperties | undefined =
    placement.top
      ? {
          position: "fixed",
          left: placement.top.left,
          top: placement.top.top,
          width: "max-content",
          maxWidth,
          zIndex: 40,
        }
      : undefined;
  const bottomStyle: CSSProperties = {
    position: "fixed",
    left: placement.bottom.left,
    top: placement.bottom.top,
    width: "max-content",
    maxWidth,
    zIndex: 40,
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
    <>
      {topBar && topStyle && (
        <div ref={topRef} style={topStyle}>
          {topBar}
        </div>
      )}
      <div ref={bottomRef} style={bottomStyle}>
        <ScreenshotToolbar {...toolbar} style={toolbarStyle} />
      </div>
    </>
  );
}
