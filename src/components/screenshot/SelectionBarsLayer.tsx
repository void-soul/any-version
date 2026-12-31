import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { GripVertical } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Rect } from "./annotationModel";
import ScreenshotToolbar, { type ScreenshotToolbarProps } from "./ScreenshotToolbar";
import { barsPlacement, clampBarPosition, type BarSize } from "./selectionGeometry";

interface SelectionBarsLayerProps {
  topBar: ReactNode | null;
  toolbar: ScreenshotToolbarProps;
  selection: Rect;
  viewport: { w: number; h: number };
}

type BarId = "top" | "bottom";
type BarPoint = { left: number; top: number };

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
 * 两条左侧带拖动手柄，可手动拖到任意位置（夹取在视口内）；位置只存组件状态，
 * 取消选区/重新截图后自动回到默认布局。
 */
export default function SelectionBarsLayer({
  topBar,
  toolbar,
  selection,
  viewport,
}: SelectionBarsLayerProps) {
  const { t } = useTranslation();
  const topRef = useRef<HTMLDivElement | null>(null);
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const topSize = useMeasuredSize(topRef, DEFAULT_TOP_SIZE, topBar !== null);
  const bottomSize = useMeasuredSize(bottomRef, DEFAULT_BOTTOM_SIZE, true);
  const [dragged, setDragged] = useState<{ top: BarPoint | null; bottom: BarPoint | null }>({
    top: null,
    bottom: null,
  });
  const dragRef = useRef<{
    bar: BarId;
    startX: number;
    startY: number;
    origLeft: number;
    origTop: number;
  } | null>(null);

  const placement = barsPlacement(topBar ? topSize : null, bottomSize, selection, viewport);
  const topPos = dragged.top ?? placement.top;
  const bottomPos = dragged.bottom ?? placement.bottom;
  const maxWidth = Math.max(240, viewport.w - 24);

  const beginDrag = (bar: BarId, event: React.PointerEvent<HTMLButtonElement>) => {
    const base = bar === "top" ? topPos : bottomPos;
    if (!base) return;
    event.preventDefault();
    event.stopPropagation();
    dragRef.current = {
      bar,
      startX: event.clientX,
      startY: event.clientY,
      origLeft: base.left,
      origTop: base.top,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const moveDrag = (event: React.PointerEvent<HTMLButtonElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const size = drag.bar === "top" ? topSize : bottomSize;
    const next = clampBarPosition(
      {
        left: drag.origLeft + event.clientX - drag.startX,
        top: drag.origTop + event.clientY - drag.startY,
      },
      size,
      viewport,
    );
    setDragged((prev) => (drag.bar === "top" ? { ...prev, top: next } : { ...prev, bottom: next }));
  };

  const endDrag = (event: React.PointerEvent<HTMLButtonElement>) => {
    if (!dragRef.current) return;
    dragRef.current = null;
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      // 指针已释放，忽略。
    }
  };

  const grip = (bar: BarId) => (
    <button
      type="button"
      title={t("screenshot.dragToolbar")}
      aria-label={t("screenshot.dragToolbar")}
      onPointerDown={(event) => beginDrag(bar, event)}
      onPointerMove={moveDrag}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      style={{ touchAction: "none", cursor: "grab" }}
      className="flex h-9 w-4 shrink-0 items-center justify-center rounded-md border border-white/10 bg-slate-900/95 text-slate-400 shadow-xl transition hover:text-white"
    >
      <GripVertical className="w-3 h-3" />
    </button>
  );

  const barWrapperStyle: CSSProperties = {
    display: "flex",
    alignItems: "center",
    gap: 6,
    width: "max-content",
    maxWidth,
    zIndex: 40,
  };
  const topStyle: CSSProperties | undefined = topPos
    ? {
        ...barWrapperStyle,
        position: "fixed",
        left: topPos.left,
        top: topPos.top,
      }
    : undefined;
  const bottomStyle: CSSProperties = {
    ...barWrapperStyle,
    position: "fixed",
    left: bottomPos.left,
    top: bottomPos.top,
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
          {grip("top")}
          {topBar}
        </div>
      )}
      <div ref={bottomRef} style={bottomStyle}>
        {grip("bottom")}
        <ScreenshotToolbar {...toolbar} style={toolbarStyle} />
      </div>
    </>
  );
}
