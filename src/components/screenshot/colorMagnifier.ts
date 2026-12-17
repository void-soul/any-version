import type { Point } from "./annotationModel";

/** 取色放大镜几何：11×9 个物理像素格，每格 12 CSS 像素，中心格标记取样像素。 */
export const MAGNIFIER_COLS = 11;
export const MAGNIFIER_ROWS = 9;
export const MAGNIFIER_CELL = 12;
export const MAGNIFIER_CENTER_COL = Math.floor(MAGNIFIER_COLS / 2);
export const MAGNIFIER_CENTER_ROW = Math.floor(MAGNIFIER_ROWS / 2);
export const MAGNIFIER_GRID_WIDTH = MAGNIFIER_COLS * MAGNIFIER_CELL;
export const MAGNIFIER_GRID_HEIGHT = MAGNIFIER_ROWS * MAGNIFIER_CELL;
export const MAGNIFIER_OFFSET = 18;
export const MAGNIFIER_MARGIN = 4;
export const MAGNIFIER_OUT_OF_BOUNDS = "#141418";

export interface MagnifierSize {
  w: number;
  h: number;
}

/** 把物理坐标夹取到冻结帧内的整数像素坐标。 */
export function clampPhysicalPoint(point: Point, width: number, height: number): Point {
  if (width <= 0 || height <= 0) return { x: 0, y: 0 };
  return {
    x: Math.min(width - 1, Math.max(0, Math.floor(point.x))),
    y: Math.min(height - 1, Math.max(0, Math.floor(point.y))),
  };
}

/** 放大镜相对光标的定位：默认右下偏移，放不下翻到左侧/上侧，并至少留出 margin。 */
export function magnifierPlacement(
  cursor: Point,
  panel: MagnifierSize,
  viewport: MagnifierSize,
  offset = MAGNIFIER_OFFSET,
  margin = MAGNIFIER_MARGIN,
): Point {
  const maxLeft = Math.max(margin, viewport.w - panel.w - margin);
  const maxTop = Math.max(margin, viewport.h - panel.h - margin);
  let left = cursor.x + offset;
  if (left > maxLeft) left = cursor.x - offset - panel.w;
  let top = cursor.y + offset;
  if (top > maxTop) top = cursor.y - offset - panel.h;
  return {
    x: Math.min(maxLeft, Math.max(margin, left)),
    y: Math.min(maxTop, Math.max(margin, top)),
  };
}
