import type { Point, Rect } from "./annotationModel";
import type { ScreenshotMonitor, ScreenshotWindowRect } from "./api";

export interface LocalWindow {
  title: string;
  rect: Rect;
}

export function normalizeRect(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

export function clampRect(rect: Rect, maxWidth: number, maxHeight: number): Rect {
  const x = Math.min(Math.max(0, rect.x), maxWidth);
  const y = Math.min(Math.max(0, rect.y), maxHeight);
  const right = Math.min(Math.max(x, rect.x + rect.width), maxWidth);
  const bottom = Math.min(Math.max(y, rect.y + rect.height), maxHeight);
  return { x, y, width: right - x, height: bottom - y };
}

export function rectFromPoints(a: Point, b: Point, maxWidth: number, maxHeight: number): Rect {
  return clampRect(normalizeRect(a, b), maxWidth, maxHeight);
}

export function intersectRect(a: Rect, b: Rect): Rect | null {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const right = Math.min(a.x + a.width, b.x + b.width);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  if (right <= x || bottom <= y) return null;
  return { x, y, width: right - x, height: bottom - y };
}

/** 把虚拟屏幕坐标的窗口矩形映射为当前显示器内的局部矩形（已裁剪到显示器范围）。 */
export function localWindowRects(
  windows: ScreenshotWindowRect[],
  monitor: Pick<ScreenshotMonitor, "x" | "y" | "width" | "height">,
): LocalWindow[] {
  const out: LocalWindow[] = [];
  for (const win of windows) {
    const local: Rect = {
      x: win.x - monitor.x,
      y: win.y - monitor.y,
      width: win.width,
      height: win.height,
    };
    const clipped = intersectRect(local, { x: 0, y: 0, width: monitor.width, height: monitor.height });
    if (!clipped) continue;
    if (clipped.width < 8 || clipped.height < 8) continue;
    out.push({ title: win.title, rect: clipped });
  }
  return out;
}

/** 命中光标下的顶层窗口（列表顺序为 Z 序自上而下，取第一个包含点的）。 */
export function pickWindowAt(windows: LocalWindow[], point: Point): LocalWindow | null {
  for (const win of windows) {
    const r = win.rect;
    if (point.x >= r.x && point.x <= r.x + r.width && point.y >= r.y && point.y <= r.y + r.height) {
      return win;
    }
  }
  return null;
}

export function pointInRect(point: Point, rect: Rect): boolean {
  return (
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height
  );
}

const EDGE_MARGIN = 12;
const SELECTION_GAP = 8;

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(min, value), Math.max(min, max));
}

/** 选区物理像素矩形换算为视口 CSS 像素（uiScale = 物理像素 / CSS 像素，非法值回退为 1）。 */
export function rectToCss(rect: Rect, uiScale: number): Rect {
  const scale = uiScale > 0 ? uiScale : 1;
  return {
    x: rect.x / scale,
    y: rect.y / scale,
    width: rect.width / scale,
    height: rect.height / scale,
  };
}

export interface BarSize {
  width: number;
  height: number;
}

export interface BarsPlacementResult {
  /** 上方选区属性横条位置（topBar 为 null 时返回 null） */
  top: { left: number; top: number } | null;
  /** 标注工具栏位置 */
  bottom: { left: number; top: number };
}

function horizontalSlot(bar: BarSize, selection: Rect, viewportW: number): number {
  const maxLeft = Math.max(EDGE_MARGIN, viewportW - bar.width - EDGE_MARGIN);
  return Math.round(clamp(selection.x, EDGE_MARGIN, maxLeft));
}

/**
 * 选区「上方属性横条 + 下方标注横栏」联合定位（视口 CSS 像素）。
 * - 水平左对齐选区左边缘并夹取到视口内，避免宽工具栏配窄选区时向左大幅伸出。
 * - 竖向联合计算两条位置：一上一下优先；放不下时按从上到下 [属性条, 标注栏] 顺序整体放到选区下方，再退到选区上方；
 *   上下都放不下时叠放在视口底部并整体夹取——任意情况下两条栏互不重叠。
 */
export function barsPlacement(
  topBar: BarSize | null,
  bottomBar: BarSize,
  selection: Rect,
  viewport: { w: number; h: number },
): BarsPlacementResult {
  const bottomLeft = horizontalSlot(bottomBar, selection, viewport.w);
  const bottomMaxTop = Math.max(EDGE_MARGIN, viewport.h - bottomBar.height - EDGE_MARGIN);

  if (!topBar) {
    const below = selection.y + selection.height + SELECTION_GAP;
    const above = selection.y - bottomBar.height - SELECTION_GAP;
    const top = below <= bottomMaxTop ? below : above >= EDGE_MARGIN ? above : bottomMaxTop;
    return {
      top: null,
      bottom: { left: bottomLeft, top: Math.round(clamp(top, EDGE_MARGIN, bottomMaxTop)) },
    };
  }

  const topLeft = horizontalSlot(topBar, selection, viewport.w);
  const belowY = selection.y + selection.height + SELECTION_GAP;

  // 1) 一上一下：属性条在选区上方，标注栏在选区下方
  const splitTopY = selection.y - topBar.height - SELECTION_GAP;
  if (splitTopY >= EDGE_MARGIN && belowY + bottomBar.height <= viewport.h - EDGE_MARGIN) {
    return {
      top: { left: topLeft, top: Math.round(splitTopY) },
      bottom: { left: bottomLeft, top: Math.round(belowY) },
    };
  }

  // 2) 都放在选区下方（属性条紧贴选区，标注栏紧随其下）
  const belowPairBottomY = belowY + topBar.height + SELECTION_GAP;
  if (belowPairBottomY + bottomBar.height <= viewport.h - EDGE_MARGIN) {
    return {
      top: { left: topLeft, top: Math.round(belowY) },
      bottom: { left: bottomLeft, top: Math.round(belowPairBottomY) },
    };
  }

  // 3) 都放在选区上方（从上到下保持 [属性条, 标注栏] 顺序，标注栏紧贴选区）
  const aboveToolbarY = selection.y - bottomBar.height - SELECTION_GAP;
  const abovePropsY = aboveToolbarY - topBar.height - SELECTION_GAP;
  if (abovePropsY >= EDGE_MARGIN) {
    return {
      top: { left: topLeft, top: Math.round(abovePropsY) },
      bottom: { left: bottomLeft, top: Math.round(aboveToolbarY) },
    };
  }

  // 4) 上下空间都不够（如选区几乎占满全屏）：叠放在视口底部，确保两条互不重叠且不出视口
  const stackHeight = topBar.height + SELECTION_GAP + bottomBar.height;
  const maxStackTop = Math.max(EDGE_MARGIN, viewport.h - stackHeight - EDGE_MARGIN);
  const fallbackTop = clamp(viewport.h - stackHeight - EDGE_MARGIN, EDGE_MARGIN, maxStackTop);
  return {
    top: { left: topLeft, top: Math.round(fallbackTop) },
    bottom: { left: bottomLeft, top: Math.round(fallbackTop + topBar.height + SELECTION_GAP) },
  };
}

/**
 * 手动拖动工具栏后的位置夹取：整条（含拖动手柄）保持在视口内并保留边距。
 * 视口内放不下时贴左上边距，避免工具栏被拖出屏幕丢失。
 */
export function clampBarPosition(
  pos: { left: number; top: number },
  bar: BarSize,
  viewport: { w: number; h: number },
): { left: number; top: number } {
  const maxLeft = Math.max(EDGE_MARGIN, viewport.w - bar.width - EDGE_MARGIN);
  const maxTop = Math.max(EDGE_MARGIN, viewport.h - bar.height - EDGE_MARGIN);
  return {
    left: Math.round(clamp(pos.left, EDGE_MARGIN, maxLeft)),
    top: Math.round(clamp(pos.top, EDGE_MARGIN, maxTop)),
  };
}
