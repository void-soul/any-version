/** 箭头几何纯函数：直线/二次贝塞尔曲线采样、箭头方向与杆部裁剪（渲染、命中测试、导出共用）。 */
import type { Annotation, Point } from "./annotationModel";

/** 曲线箭头的控制点；非曲线箭头返回 null。 */
export function arrowCurveControl(ann: Annotation): Point | null {
  if (ann.kind !== "arrow" || !ann.curved) return null;
  return ann.points[2] ?? null;
}

/** 两点箭头的默认曲线控制点（沿起终点左法线拱起）。 */
export function defaultArrowControl(start: Point, end: Point): Point {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const len = Math.hypot(dx, dy);
  if (len < 1e-6) {
    return { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 };
  }
  const offset = Math.max(12, len * 0.22);
  return {
    x: (start.x + end.x) / 2 + (dy / len) * offset,
    y: (start.y + end.y) / 2 - (dx / len) * offset,
  };
}

export function quadraticPoint(a: Point, control: Point, b: Point, t: number): Point {
  const u = 1 - t;
  return {
    x: u * u * a.x + 2 * u * t * control.x + t * t * b.x,
    y: u * u * a.y + 2 * u * t * control.y + t * t * b.y,
  };
}

/** 箭头的折线近似（直线为两点；曲线按采样点），用于命中测试与范围计算。 */
export function arrowPolyline(ann: Annotation, segments = 32): Point[] {
  const [a, b] = ann.points;
  if (!a || !b) return ann.points.slice();
  const control = arrowCurveControl(ann);
  if (!control) return [a, b];
  const count = Math.max(4, Math.round(segments));
  const out: Point[] = [];
  for (let i = 0; i <= count; i += 1) {
    out.push(quadraticPoint(a, control, b, i / count));
  }
  return out;
}

/** 箭头头部方向：直线沿起终点方向，曲线沿终点处切线方向。 */
export function arrowHeadAngle(ann: Annotation): number {
  const [a, b] = ann.points;
  if (!a || !b) return 0;
  const control = arrowCurveControl(ann);
  if (!control) return Math.atan2(b.y - a.y, b.x - a.x);
  const dx = b.x - control.x;
  const dy = b.y - control.y;
  if (Math.hypot(dx, dy) < 1e-6) return Math.atan2(b.y - a.y, b.x - a.x);
  return Math.atan2(dy, dx);
}

export interface ArrowShaft {
  start: Point;
  /** 杆部终点（已从尖端回退 trim 距离，避免线帽从箭头尖角露出）。 */
  end: Point;
  control: Point | null;
  headAngle: number;
}

/** 计算箭头杆部路径，末端按箭头头部长度回退；曲线回退后重新参数化控制点保持平滑。 */
export function arrowShaft(ann: Annotation, trim: number): ArrowShaft {
  const [a, b] = ann.points;
  const headAngle = arrowHeadAngle(ann);
  if (!a || !b) return { start: a ?? { x: 0, y: 0 }, end: b ?? a ?? { x: 0, y: 0 }, control: null, headAngle };
  const control = arrowCurveControl(ann);
  if (!control) {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len = Math.hypot(dx, dy);
    if (len < 1e-6) return { start: a, end: b, control: null, headAngle };
    const kept = Math.max(0, len - trim);
    return {
      start: a,
      end: { x: a.x + (dx * kept) / len, y: a.y + (dy * kept) / len },
      control: null,
      headAngle,
    };
  }
  const chord = Math.hypot(b.x - a.x, b.y - a.y);
  let tStop = 0;
  if (trim < chord) {
    let lo = 0;
    let hi = 1;
    for (let i = 0; i < 24; i += 1) {
      const mid = (lo + hi) / 2;
      const p = quadraticPoint(a, control, b, mid);
      if (Math.hypot(p.x - b.x, p.y - b.y) > trim) lo = mid;
      else hi = mid;
    }
    tStop = (lo + hi) / 2;
  }
  const end = quadraticPoint(a, control, b, tStop);
  const subControl = {
    x: a.x + (control.x - a.x) * tStop,
    y: a.y + (control.y - a.y) * tStop,
  };
  return { start: a, end, control: subControl, headAngle };
}
