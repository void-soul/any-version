/** 截图选区形状模型与几何（纯函数，无 DOM 依赖，便于单测）。 */
import type { Point, Rect } from "./annotationModel";

export type SelectionKind = "rect" | "ellipse" | "free" | "polygon";

export type SelectionShape =
  | { kind: "rect"; rect: Rect; cornerRadius: number }
  | { kind: "ellipse"; rect: Rect }
  | { kind: "free" | "polygon"; points: Point[]; cornerRadius: number };

export type SelectionHandle = "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "nw";

export type SizeField = "x" | "y" | "width" | "height";

export const MIN_SELECTION_SIZE = 4;

const HANDLES: SelectionHandle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

function positiveRect(rect: Rect): Rect {
  return {
    x: rect.x,
    y: rect.y,
    width: Math.max(0, rect.width),
    height: Math.max(0, rect.height),
  };
}

export function clampCornerRadius(bounds: Rect, radius: number): number {
  if (!Number.isFinite(radius) || radius <= 0) return 0;
  const max = Math.max(0, Math.min(bounds.width, bounds.height) / 2);
  return Math.min(radius, max);
}

export function rectSelection(rect: Rect, cornerRadius = 0): SelectionShape {
  const bounds = positiveRect(rect);
  return { kind: "rect", rect: bounds, cornerRadius: clampCornerRadius(bounds, cornerRadius) };
}

export function ellipseSelection(rect: Rect): SelectionShape {
  return { kind: "ellipse", rect: positiveRect(rect) };
}

export function polygonSelection(
  points: Point[],
  kind: "free" | "polygon" = "polygon",
  cornerRadius = 0,
): SelectionShape {
  const shape: SelectionShape = {
    kind,
    points: points.map((p) => ({ x: p.x, y: p.y })),
    cornerRadius: 0,
  };
  return setSelectionCornerRadius(shape, cornerRadius);
}

export function selectionBounds(shape: SelectionShape): Rect {
  if (shape.kind === "rect" || shape.kind === "ellipse") return { ...shape.rect };
  if (shape.points.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of shape.points) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

function pointInPolygon(points: Point[], p: Point): boolean {
  if (points.length < 3) return false;
  let inside = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i, i += 1) {
    const a = points[i];
    const b = points[j];
    const intersects =
      a.y > p.y !== b.y > p.y &&
      p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x;
    if (intersects) inside = !inside;
  }
  return inside;
}

/** 点是否落在选区内（用于拖动移动与双击确认的命中判定）。 */
export function shapeContains(shape: SelectionShape, p: Point): boolean {
  if (shape.kind === "rect") {
    const r = shape.rect;
    return p.x >= r.x && p.x <= r.x + r.width && p.y >= r.y && p.y <= r.y + r.height;
  }
  if (shape.kind === "ellipse") {
    const r = shape.rect;
    const rx = r.width / 2;
    const ry = r.height / 2;
    if (rx <= 0 || ry <= 0) return false;
    const dx = (p.x - (r.x + rx)) / rx;
    const dy = (p.y - (r.y + ry)) / ry;
    return dx * dx + dy * dy <= 1;
  }
  return pointInPolygon(shape.points, p);
}

/** 选区外接矩形上某个控制点的物理坐标。 */
export function handlePoint(bounds: Rect, handle: SelectionHandle): Point {
  const left = bounds.x;
  const right = bounds.x + bounds.width;
  const top = bounds.y;
  const bottom = bounds.y + bounds.height;
  const cx = bounds.x + bounds.width / 2;
  const cy = bounds.y + bounds.height / 2;
  switch (handle) {
    case "n":
      return { x: cx, y: top };
    case "ne":
      return { x: right, y: top };
    case "e":
      return { x: right, y: cy };
    case "se":
      return { x: right, y: bottom };
    case "s":
      return { x: cx, y: bottom };
    case "sw":
      return { x: left, y: bottom };
    case "w":
      return { x: left, y: cy };
    case "nw":
      return { x: left, y: top };
  }
}

/** 命中选区控制点（取容差内最近的一个）；未命中返回 null。 */
export function hitSelectionHandle(
  shape: SelectionShape,
  p: Point,
  tolerance = 8,
): SelectionHandle | null {
  const bounds = selectionBounds(shape);
  if (bounds.width <= 0 || bounds.height <= 0) return null;
  let best: SelectionHandle | null = null;
  let bestDist = tolerance;
  for (const handle of HANDLES) {
    const hp = handlePoint(bounds, handle);
    const dist = Math.hypot(p.x - hp.x, p.y - hp.y);
    if (dist <= bestDist) {
      best = handle;
      bestDist = dist;
    }
  }
  return best;
}

/** 拖动平移选区并夹取在显示器范围内（多边形/自由形状整体平移点位）。 */
export function moveSelection(
  shape: SelectionShape,
  dx: number,
  dy: number,
  area: { width: number; height: number },
): SelectionShape {
  const b = selectionBounds(shape);
  const minDx = -b.x;
  const maxDx = Math.max(minDx, area.width - b.x - b.width);
  const minDy = -b.y;
  const maxDy = Math.max(minDy, area.height - b.y - b.height);
  const clampedDx = Math.min(Math.max(dx, minDx), maxDx);
  const clampedDy = Math.min(Math.max(dy, minDy), maxDy);
  if (clampedDx === 0 && clampedDy === 0) return shape;
  if (shape.kind === "rect" || shape.kind === "ellipse") {
    return {
      ...shape,
      rect: { ...shape.rect, x: shape.rect.x + clampedDx, y: shape.rect.y + clampedDy },
    };
  }
  return {
    ...shape,
    points: shape.points.map((p) => ({ x: p.x + clampedDx, y: p.y + clampedDy })),
  };
}

export interface ResizeBoundsOptions {
  minSize: number;
  maxWidth: number;
  maxHeight: number;
  /** 角点拖动时保持原始宽高比（Shift）。 */
  keepAspect?: boolean;
}

/** 根据拖动控制点与位移计算新的选区外接矩形，夹取在显示器范围内并保证最小尺寸。 */
export function handleResizeBounds(
  bounds: Rect,
  handle: SelectionHandle,
  dx: number,
  dy: number,
  opts: ResizeBoundsOptions,
): Rect {
  const { minSize, maxWidth, maxHeight, keepAspect = false } = opts;
  const movingLeft = handle.includes("w");
  const movingRight = handle.includes("e");
  const movingTop = handle.includes("n");
  const movingBottom = handle.includes("s");
  const origRight = bounds.x + bounds.width;
  const origBottom = bounds.y + bounds.height;
  const widthLimit = Math.max(minSize, movingLeft ? origRight : maxWidth - bounds.x);
  const heightLimit = Math.max(minSize, movingTop ? origBottom : maxHeight - bounds.y);
  let width = bounds.width;
  let height = bounds.height;
  if (movingRight) width = bounds.width + dx;
  else if (movingLeft) width = bounds.width - dx;
  if (movingBottom) height = bounds.height + dy;
  else if (movingTop) height = bounds.height - dy;

  const corner = movingLeft !== movingRight && movingTop !== movingBottom;
  const keep = keepAspect && corner && bounds.width > 0 && bounds.height > 0;
  const ratio = bounds.height > 0 ? bounds.width / bounds.height : 1;
  if (keep) {
    const horizontalDominant = Math.abs(dx) * bounds.height >= Math.abs(dy) * bounds.width;
    if (horizontalDominant) height = width / ratio;
    else width = height * ratio;
  }
  width = Math.max(minSize, Math.min(widthLimit, width));
  height = Math.max(minSize, Math.min(heightLimit, height));
  if (keep) {
    if (width / ratio <= heightLimit) height = width / ratio;
    else width = height * ratio;
    width = Math.max(minSize, Math.min(widthLimit, width));
    height = Math.max(minSize, Math.min(heightLimit, height));
  }
  const left = movingLeft ? origRight - width : bounds.x;
  const top = movingTop ? origBottom - height : bounds.y;
  return { x: left, y: top, width, height };
}

/** 保持形状类型把选区缩放到新的外接矩形（多边形/自由形状按比例缩放点位）。 */
export function scaleSelectionToBounds(shape: SelectionShape, bounds: Rect): SelectionShape {
  const next = positiveRect(bounds);
  if (shape.kind === "rect") {
    return { kind: "rect", rect: next, cornerRadius: clampCornerRadius(next, shape.cornerRadius) };
  }
  if (shape.kind === "ellipse") return { kind: "ellipse", rect: next };
  const original = selectionBounds(shape);
  const sx = original.width > 0 ? next.width / original.width : 1;
  const sy = original.height > 0 ? next.height / original.height : 1;
  const mapped = shape.points.map((p) => ({
    x: next.x + (p.x - original.x) * sx,
    y: next.y + (p.y - original.y) * sy,
  }));
  return {
    kind: shape.kind,
    points: mapped,
    cornerRadius: clampCornerRadius(next, shape.cornerRadius),
  };
}

/** 修改圆角半径（夹取到短边一半；椭圆不支持圆角，原样返回）。 */
export function setSelectionCornerRadius(shape: SelectionShape, radius: number): SelectionShape {
  if (shape.kind === "ellipse") return shape;
  return { ...shape, cornerRadius: clampCornerRadius(selectionBounds(shape), radius) };
}

/** 保持外接矩形把选区切换为另一种形状（矩形→多边形取四角，椭圆→多边形采样 24 边形）。 */
export function convertSelectionKind(shape: SelectionShape, kind: SelectionKind): SelectionShape {
  if (shape.kind === kind) return shape;
  const bounds = selectionBounds(shape);
  if (shape.kind === "rect" || shape.kind === "ellipse") {
    const r = shape.rect;
    if (kind === "rect") return rectSelection(r, 0);
    if (kind === "ellipse") return ellipseSelection(r);
    if (shape.kind === "rect") {
      const corners: Point[] = [
        { x: r.x, y: r.y },
        { x: r.x + r.width, y: r.y },
        { x: r.x + r.width, y: r.y + r.height },
        { x: r.x, y: r.y + r.height },
      ];
      return polygonSelection(corners, kind, shape.cornerRadius);
    }
    const cx = r.x + r.width / 2;
    const cy = r.y + r.height / 2;
    const rx = r.width / 2;
    const ry = r.height / 2;
    const steps = 24;
    const points: Point[] = [];
    for (let i = 0; i < steps; i += 1) {
      const angle = (Math.PI * 2 * i) / steps;
      points.push({ x: cx + Math.cos(angle) * rx, y: cy + Math.sin(angle) * ry });
    }
    return polygonSelection(points, kind, 0);
  }
  if (kind === "rect") return rectSelection(bounds, shape.cornerRadius);
  if (kind === "ellipse") return ellipseSelection(bounds);
  return { ...shape, kind };
}

/** 确认前把选区坐标取整，保证标注/导出使用整数像素。 */
export function roundSelectionShape(shape: SelectionShape): SelectionShape {
  const roundRect = (r: Rect): Rect => ({
    x: Math.round(r.x),
    y: Math.round(r.y),
    width: Math.max(1, Math.round(r.width)),
    height: Math.max(1, Math.round(r.height)),
  });
  if (shape.kind === "rect") {
    const rect = roundRect(shape.rect);
    return {
      kind: "rect",
      rect,
      cornerRadius: Math.round(clampCornerRadius(rect, shape.cornerRadius)),
    };
  }
  if (shape.kind === "ellipse") return { kind: "ellipse", rect: roundRect(shape.rect) };
  const points = shape.points.map((p) => ({ x: Math.round(p.x), y: Math.round(p.y) }));
  const rounded: SelectionShape = { ...shape, points };
  return {
    ...rounded,
    cornerRadius: Math.round(clampCornerRadius(selectionBounds(rounded), shape.cornerRadius)),
  };
}

/** 选区状态签名（用于触发仅与选区几何相关的一次性副作用，如二维码扫描）。 */
export function selectionSignature(shape: SelectionShape): string {
  const b = selectionBounds(shape);
  const count = shape.kind === "free" || shape.kind === "polygon" ? shape.points.length : 0;
  return `${shape.kind}:${Math.round(b.x)},${Math.round(b.y)},${Math.round(b.width)},${Math.round(b.height)}:${count}`;
}
