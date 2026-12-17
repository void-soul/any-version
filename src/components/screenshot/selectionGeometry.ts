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

/** 计算标注工具栏在选区附近的固定定位（视口 CSS 像素）：优先放在选区下方，放不下则放到上方。 */
export function toolbarPlacement(
  crop: Rect,
  uiScale: number,
  viewport: { w: number; h: number },
): { left: number; top: number; maxWidth: number } {
  const left = crop.x / uiScale;
  const top = crop.y / uiScale;
  const bottom = top + crop.height / uiScale;
  // 主条 + 第二行参数条的总高度约 80 CSS 像素，给上下各留出空间避免第二行超出视口。
  const barHeight = 86;
  const toolbarTop = bottom + barHeight <= viewport.h ? bottom + 10 : Math.max(8, top - barHeight);
  const toolbarLeft = viewport.w > 640 ? Math.max(8, Math.min(left, viewport.w - 620)) : 8;
  return { left: toolbarLeft, top: toolbarTop, maxWidth: Math.max(240, viewport.w - 16) };
}
