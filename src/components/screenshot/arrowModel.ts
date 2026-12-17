/** 箭头标注的样式与手柄拖拽纯函数（虚线/曲线、端点与曲线控制点）。 */
import { arrowCurveControl, defaultArrowControl } from "./arrowGeometry";
import type { Annotation, HistoryState, Point } from "./annotationModel";

function pushHistory(state: HistoryState, annotations: Annotation[]): HistoryState {
  return { annotations, past: [...state.past, state.annotations], future: [] };
}

/** 修改箭头样式（虚线/曲线）；首次开启曲线时生成默认控制点，其余情况保留原控制点。 */
export function setArrowStyle(
  state: HistoryState,
  id: number,
  patch: { dashed?: boolean; curved?: boolean },
): HistoryState {
  let changed = false;
  const next = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "arrow") return item;
    const dashed = patch.dashed !== undefined ? patch.dashed : Boolean(item.dashed);
    const curved = patch.curved !== undefined ? patch.curved : Boolean(item.curved);
    if (dashed === Boolean(item.dashed) && curved === Boolean(item.curved)) return item;
    if (curved && item.points.length >= 2 && !item.points[2]) {
      changed = true;
      return {
        ...item,
        dashed,
        curved,
        points: [...item.points, defaultArrowControl(item.points[0], item.points[1])],
      };
    }
    changed = true;
    return { ...item, dashed, curved };
  });
  return changed ? pushHistory(state, next) : state;
}

/** 箭头控制点/端点手柄：起点、终点，以及曲线箭头额外的控制点。 */
export function arrowHandlePoints(
  ann: Annotation,
): Array<{ index: number; point: Point; control: boolean }> {
  if (ann.kind !== "arrow") return [];
  const out: Array<{ index: number; point: Point; control: boolean }> = [];
  if (ann.points[0]) out.push({ index: 0, point: ann.points[0], control: false });
  if (ann.points[1]) out.push({ index: 1, point: ann.points[1], control: false });
  const control = arrowCurveControl(ann);
  if (control) out.push({ index: 2, point: control, control: true });
  return out;
}

/** 命中箭头手柄（返回 points 下标），按距离取最近的一个。 */
export function hitTestArrowHandle(ann: Annotation, p: Point, tolerance = 8): number | null {
  let best: { index: number; distance: number } | null = null;
  for (const handle of arrowHandlePoints(ann)) {
    const distance = Math.hypot(p.x - handle.point.x, p.y - handle.point.y);
    if (distance <= tolerance && (!best || distance < best.distance)) {
      best = { index: handle.index, distance };
    }
  }
  return best ? best.index : null;
}

/** 拖拽箭头端点/控制点时的实时预览（不写历史）。 */
export function previewArrowPoint(
  state: HistoryState,
  id: number,
  index: number,
  point: Point,
): HistoryState {
  const annotations = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "arrow" || index < 0 || index >= item.points.length) return item;
    return {
      ...item,
      points: item.points.map((p, i) => (i === index ? { x: point.x, y: point.y } : p)),
    };
  });
  return { ...state, annotations };
}

/** 结束箭头端点/控制点拖拽：写入一次历史。 */
export function finishArrowPointDrag(
  state: HistoryState,
  id: number,
  index: number,
  point: Point,
  snapshot: Annotation[],
): HistoryState {
  let found = false;
  const annotations = state.annotations.map((item) => {
    if (item.id !== id || item.kind !== "arrow" || index < 0 || index >= item.points.length) return item;
    found = true;
    const current = item.points[index];
    if (current.x === point.x && current.y === point.y) return item;
    return {
      ...item,
      points: item.points.map((p, i) => (i === index ? { x: point.x, y: point.y } : p)),
    };
  });
  if (!found) return state;
  return { annotations, past: [...state.past, snapshot], future: [] };
}
