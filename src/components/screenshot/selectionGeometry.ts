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

/** 选区调整面板定位（视口 CSS 像素）：优先贴选区左侧，放不下改右侧，两侧都不足时选空间较大一侧并夹取到视口内。 */
export function selectionPanelPlacement(
  panel: { width: number; height: number },
  selection: Rect,
  viewport: { w: number; h: number },
): { left: number; top: number } {
  const leftSide = selection.x - panel.width - SELECTION_GAP;
  const rightSide = selection.x + selection.width + SELECTION_GAP;
  const maxLeft = Math.max(EDGE_MARGIN, viewport.w - panel.width - EDGE_MARGIN);
  let left: number;
  if (leftSide >= EDGE_MARGIN) {
    left = leftSide;
  } else if (rightSide <= maxLeft) {
    left = rightSide;
  } else {
    const leftSpace = selection.x;
    const rightSpace = viewport.w - (selection.x + selection.width);
    left = rightSpace > leftSpace ? rightSide : leftSide;
  }
  const maxTop = Math.max(EDGE_MARGIN, viewport.h - panel.height - EDGE_MARGIN);
  return {
    left: Math.round(clamp(left, EDGE_MARGIN, maxLeft)),
    top: Math.round(clamp(selection.y, EDGE_MARGIN, maxTop)),
  };
}

/** 底部标注栏定位（视口 CSS 像素）：优先贴选区下方并水平居中，下方放不下翻到上方，上下都不足回退视口底部。 */
export function toolbarPlacement(
  toolbar: { width: number; height: number },
  selection: Rect,
  viewport: { w: number; h: number },
): { left: number; top: number } {
  const maxLeft = Math.max(EDGE_MARGIN, viewport.w - toolbar.width - EDGE_MARGIN);
  const centered = selection.x + (selection.width - toolbar.width) / 2;
  const below = selection.y + selection.height + SELECTION_GAP;
  const above = selection.y - toolbar.height - SELECTION_GAP;
  const maxTop = Math.max(EDGE_MARGIN, viewport.h - toolbar.height - EDGE_MARGIN);
  let top: number;
  if (below <= maxTop) {
    top = Math.max(EDGE_MARGIN, below);
  } else if (above >= EDGE_MARGIN) {
    top = above;
  } else {
    top = maxTop;
  }
  return {
    left: Math.round(clamp(centered, EDGE_MARGIN, maxLeft)),
    top: Math.round(clamp(top, EDGE_MARGIN, maxTop)),
  };
}
