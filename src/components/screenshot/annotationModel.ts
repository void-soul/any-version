/** 标注模型（纯函数，无 DOM 依赖，便于单测）。 */
import { arrowPolyline } from "./arrowGeometry";

export type DrawKind = "rect" | "ellipse" | "arrow" | "line" | "pen" | "mosaic" | "text" | "number";
export type ToolKind = "select" | DrawKind;

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Annotation {
  id: number;
  kind: DrawKind;
  /** 物理像素坐标：两端图形为 [起点, 终点]；画笔为折线点列；文字为锚点 [原点]；编号为 [圆心] 或 [圆心, 箭头指向点]。 */
  points: Point[];
  color: string;
  strokeWidth: number;
  text?: string;
  /** 仅 kind === "number"：可编辑的编号值。 */
  number?: number;
  fontSize?: number;
  mosaicSize?: number;
  /** 仅 kind === "arrow"：虚线样式。 */
  dashed?: boolean;
  /** 仅 kind === "arrow"：曲线样式（points[2] 为二次贝塞尔控制点）。 */
  curved?: boolean;
}

export interface HistoryState {
  annotations: Annotation[];
  past: Annotation[][];
  future: Annotation[][];
}

export const NUMBER_FONT_SIZE = 24;
export const TEXT_FONT_SIZE = 20;
export const DEFAULT_MOSAIC_SIZE = 12;

export function emptyHistory(): HistoryState {
  return { annotations: [], past: [], future: [] };
}

/** 提交一次新的标注列表（记录历史，清空重做栈）。 */
export function commit(state: HistoryState, next: Annotation[]): HistoryState {
  return { annotations: next, past: [...state.past, state.annotations], future: [] };
}

export function undo(state: HistoryState): HistoryState {
  if (state.past.length === 0) return state;
  const previous = state.past[state.past.length - 1];
  return {
    annotations: previous,
    past: state.past.slice(0, -1),
    future: [state.annotations, ...state.future],
  };
}

export function redo(state: HistoryState): HistoryState {
  if (state.future.length === 0) return state;
  const next = state.future[0];
  return {
    annotations: next,
    past: [...state.past, state.annotations],
    future: state.future.slice(1),
  };
}

/** 新编号默认值：当前已有编号的最大值 + 1；没有任何编号时从 1 开始。 */
export function nextNumber(annotations: Annotation[]): number {
  let max = 0;
  for (const item of annotations) {
    if (item.kind !== "number") continue;
    if (typeof item.number === "number" && Number.isFinite(item.number)) {
      max = Math.max(max, Math.trunc(item.number));
    }
  }
  return max < 1 ? 1 : max + 1;
}

/** 只修改指定编号标注的值（其余编号保持不变）；非法值原样返回。 */
export function editNumber(state: HistoryState, id: number, value: number | string): HistoryState {
  const parsed = Math.trunc(Number(value));
  if (!Number.isFinite(parsed) || parsed < 0) return state;
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.number === parsed) return item;
    changed = true;
    return { ...item, number: parsed };
  });
  return changed ? commit(state, next) : state;
}

/** 编号步进（+/- 按钮）：最低为 1，超出范围或没有变化时不产生历史。 */
export function stepNumber(state: HistoryState, id: number, delta: number): HistoryState {
  const target = state.annotations.find((item) => item.id === id && item.kind === "number");
  if (!target || delta === 0) return state;
  const current = typeof target.number === "number" && Number.isFinite(target.number) ? Math.trunc(target.number) : 1;
  const next = Math.max(1, current + Math.trunc(delta));
  return editNumber(state, id, next);
}

/** 编号指向的箭头尖端；没有箭头时返回 null。 */
export function numberArrowTarget(ann: Annotation): Point | null {
  if (ann.kind !== "number" || ann.points.length < 2) return null;
  return ann.points[1];
}

/** 添加或移除编号的指向箭头（添加时箭头指向 fallbackTarget）。 */
export function toggleNumberArrow(state: HistoryState, id: number, fallbackTarget: Point): HistoryState {
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.points.length === 0) return item;
    changed = true;
    if (item.points.length >= 2) return { ...item, points: [item.points[0]] };
    return { ...item, points: [item.points[0], { ...fallbackTarget }] };
  });
  return changed ? commit(state, next) : state;
}

/** 修改编号箭头的指向；仅对已带箭头的编号生效。 */
export function setNumberArrowTarget(state: HistoryState, id: number, target: Point): HistoryState {
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.points.length < 2) return item;
    const current = item.points[1];
    if (current.x === target.x && current.y === target.y) return item;
    changed = true;
    return { ...item, points: [item.points[0], { x: target.x, y: target.y }] };
  });
  return changed ? commit(state, next) : state;
}

/** 移除编号的指向箭头。 */
export function removeNumberArrow(state: HistoryState, id: number): HistoryState {
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.points.length < 2) return item;
    changed = true;
    return { ...item, points: [item.points[0]] };
  });
  return changed ? commit(state, next) : state;
}

/** 拖拽箭头尖端时的实时预览（不写历史）。 */
export function previewNumberArrowTarget(state: HistoryState, id: number, target: Point): HistoryState {
  const annotations = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.points.length < 2) return item;
    return { ...item, points: [item.points[0], { x: target.x, y: target.y }] };
  });
  return { ...state, annotations };
}

/** 结束箭头尖端拖拽：写入一次历史；hide 为 true 时移除箭头。 */
export function finishNumberArrowDrag(
  state: HistoryState,
  id: number,
  target: Point,
  hide: boolean,
  snapshot: Annotation[],
): HistoryState {
  const annotations = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "number" || item.points.length < 2) return item;
    return { ...item, points: hide ? [item.points[0]] : [item.points[0], { x: target.x, y: target.y }] };
  });
  return { annotations, past: [...state.past, snapshot], future: [] };
}

/** 切换编号箭头：无箭头时添加默认指向（右下方，限制在选区内），有箭头时移除。 */
export function toggleNumberArrowAt(state: HistoryState, id: number, crop: Rect): HistoryState {
  const target = state.annotations.find((item) => item.id === id && item.kind === "number");
  if (!target || target.points.length === 0) return state;
  if (target.points.length >= 2) return toggleNumberArrow(state, id, { x: 0, y: 0 });
  const center = target.points[0];
  const r = numberRadius(target);
  return toggleNumberArrow(state, id, clampPointToRect({ x: center.x + r * 3, y: center.y + r * 3 }, crop));
}

/** 修改指定文字标注的内容；内容为空时删除该标注。无变化时不产生历史。 */
export function editText(state: HistoryState, id: number, value: string): HistoryState {
  let changed = false;
  const mapped = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "text" || (item.text ?? "") === value) return item;
    changed = true;
    return value ? { ...item, text: value } : item;
  });
  if (!changed) return state;
  const next = value ? mapped : mapped.filter((item) => item.id !== id);
  return commit(state, next);
}

/** 显式重排：按创建顺序把所有编号标注依次改为 1..n。 */
export function renumberAll(state: HistoryState): HistoryState {
  let seq = 0;
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.kind !== "number") return item;
    seq += 1;
    if (item.number === seq) return item;
    changed = true;
    return { ...item, number: seq };
  });
  return changed ? commit(state, next) : state;
}

export function removeAnnotation(state: HistoryState, id: number): HistoryState {
  const next = state.annotations.filter((item) => item.id !== id);
  return next.length === state.annotations.length ? state : commit(state, next);
}

/** 修改指定标注的颜色（其余保持不变）；无变化时原样返回。 */
export function recolorAnnotation(state: HistoryState, id: number, color: string): HistoryState {
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.color === color) return item;
    changed = true;
    return { ...item, color };
  });
  return changed ? commit(state, next) : state;
}

export function translateAnnotation(ann: Annotation, dx: number, dy: number): Annotation {
  return {
    ...ann,
    points: ann.points.map((p) => ({ x: p.x + dx, y: p.y + dy })),
  };
}

export function moveAnnotation(state: HistoryState, id: number, dx: number, dy: number): HistoryState {
  if (dx === 0 && dy === 0) return state;
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id) return item;
    changed = true;
    return translateAnnotation(item, dx, dy);
  });
  return changed ? commit(state, next) : state;
}

export function numberRadius(ann: Annotation): number {
  return Math.max(12, (ann.fontSize ?? NUMBER_FONT_SIZE) * 0.8);
}

/** 估算文字宽度（全角字符按 1 个字号宽，半角按 0.58 个字号宽）。 */
export function estimateTextWidth(text: string, fontSize: number): number {
  let units = 0;
  for (const ch of text) {
    units += ch.charCodeAt(0) > 255 ? 1 : 0.58;
  }
  return Math.max(units, 0.5) * fontSize;
}

export function annotationBounds(ann: Annotation): Rect {
  if (ann.kind === "number" && ann.points.length > 0) {
    const r = numberRadius(ann);
    const p = ann.points[0];
    let left = p.x - r;
    let top = p.y - r;
    let right = p.x + r;
    let bottom = p.y + r;
    const target = ann.points[1];
    if (target) {
      left = Math.min(left, target.x);
      top = Math.min(top, target.y);
      right = Math.max(right, target.x);
      bottom = Math.max(bottom, target.y);
    }
    return { x: left, y: top, width: right - left, height: bottom - top };
  }
  if (ann.kind === "text" && ann.points.length > 0) {
    const p = ann.points[0];
    const fontSize = ann.fontSize ?? TEXT_FONT_SIZE;
    return {
      x: p.x,
      y: p.y,
      width: estimateTextWidth(ann.text ?? "", fontSize),
      height: fontSize * 1.25,
    };
  }
  if (ann.points.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
  if (ann.kind === "arrow" && ann.points.length >= 2) {
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const p of arrowPolyline(ann)) {
      minX = Math.min(minX, p.x);
      minY = Math.min(minY, p.y);
      maxX = Math.max(maxX, p.x);
      maxY = Math.max(maxY, p.y);
    }
    if (Number.isFinite(minX)) {
      return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
    }
  }
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of ann.points) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

export function distanceToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lenSq = dx * dx + dy * dy;
  if (lenSq === 0) return Math.hypot(p.x - a.x, p.y - a.y);
  let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / lenSq;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

function pointInExpandedRect(p: Point, r: Rect, tol: number): boolean {
  return (
    p.x >= r.x - tol &&
    p.x <= r.x + r.width + tol &&
    p.y >= r.y - tol &&
    p.y <= r.y + r.height + tol
  );
}

function hitLine(points: Point[], p: Point, tol: number): boolean {
  if (points.length === 1) return Math.hypot(p.x - points[0].x, p.y - points[0].y) <= tol;
  for (let i = 1; i < points.length; i += 1) {
    if (distanceToSegment(p, points[i - 1], points[i]) <= tol) return true;
  }
  return false;
}

/** 是否点中编号箭头尖端的拖拽控制点。 */
export function hitTestNumberArrowTip(ann: Annotation, p: Point, tolerance = 8): boolean {
  const target = numberArrowTarget(ann);
  if (!target) return false;
  return Math.hypot(p.x - target.x, p.y - target.y) <= tolerance;
}

export function hitTestAnnotation(ann: Annotation, p: Point, tolerance = 4): boolean {
  if (ann.points.length === 0) return false;
  switch (ann.kind) {
    case "number": {
      const center = ann.points[0];
      if (Math.hypot(p.x - center.x, p.y - center.y) <= numberRadius(ann) + tolerance) return true;
      const target = ann.points[1];
      if (!target) return false;
      const lineTol = Math.max(ann.strokeWidth / 2, 3) + tolerance;
      return (
        distanceToSegment(p, center, target) <= lineTol ||
        Math.hypot(p.x - target.x, p.y - target.y) <= tolerance + 4
      );
    }
    case "text": {
      const bounds = annotationBounds(ann);
      return pointInExpandedRect(p, bounds, tolerance);
    }
    case "ellipse": {
      const bounds = annotationBounds(ann);
      const rx = bounds.width / 2 + tolerance;
      const ry = bounds.height / 2 + tolerance;
      if (rx <= 0 || ry <= 0) return false;
      const cx = bounds.x + bounds.width / 2;
      const cy = bounds.y + bounds.height / 2;
      return ((p.x - cx) * (p.x - cx)) / (rx * rx) + ((p.y - cy) * (p.y - cy)) / (ry * ry) <= 1;
    }
    case "rect":
    case "mosaic":
      return pointInExpandedRect(p, annotationBounds(ann), tolerance);
    case "line": {
      if (ann.points.length < 2) return hitLine(ann.points, p, tolerance);
      return distanceToSegment(p, ann.points[0], ann.points[1]) <= Math.max(ann.strokeWidth / 2, 3) + tolerance;
    }
    case "arrow": {
      if (ann.points.length < 2) return hitLine(ann.points, p, tolerance);
      const lineTol = Math.max(ann.strokeWidth / 2, 3) + tolerance;
      const polyline = arrowPolyline(ann, 24);
      for (let i = 1; i < polyline.length; i += 1) {
        if (distanceToSegment(p, polyline[i - 1], polyline[i]) <= lineTol) return true;
      }
      return false;
    }
    case "pen":
      return hitLine(ann.points, p, Math.max(ann.strokeWidth / 2, 3) + tolerance);
    default:
      return false;
  }
}

/** 从最上层（数组末尾）往下找第一个命中的标注。 */
export function hitTestTopmost(annotations: Annotation[], p: Point, tolerance = 4): Annotation | null {
  for (let i = annotations.length - 1; i >= 0; i -= 1) {
    if (hitTestAnnotation(annotations[i], p, tolerance)) return annotations[i];
  }
  return null;
}

export function clampPointToRect(p: Point, rect: Rect): Point {
  return {
    x: Math.min(Math.max(p.x, rect.x), rect.x + rect.width),
    y: Math.min(Math.max(p.y, rect.y), rect.y + rect.height),
  };
}

export function createAnnotation(
  id: number,
  kind: DrawKind,
  points: Point[],
  color: string,
  strokeWidth: number,
  extra: Partial<Annotation> = {},
): Annotation {
  const base: Annotation = { id, kind, points, color, strokeWidth };
  if (kind === "text") base.fontSize = extra.fontSize ?? TEXT_FONT_SIZE;
  if (kind === "number") base.fontSize = extra.fontSize ?? NUMBER_FONT_SIZE;
  if (kind === "mosaic") base.mosaicSize = extra.mosaicSize ?? DEFAULT_MOSAIC_SIZE;
  return { ...base, ...extra };
}

/** 按绘制类型补齐默认附加属性（尺寸按屏幕缩放换算）。 */
export function extrasFor(kind: DrawKind, scale: number): Partial<Annotation> {
  if (kind === "mosaic") return { mosaicSize: Math.max(6, Math.round(DEFAULT_MOSAIC_SIZE * scale)) };
  if (kind === "text") return { fontSize: TEXT_FONT_SIZE * scale };
  if (kind === "number") return { fontSize: NUMBER_FONT_SIZE * scale };
  return {};
}
