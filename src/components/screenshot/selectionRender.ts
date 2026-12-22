/** 选区形状的画布路径与编辑手柄绘制（选择阶段、标注画布与导出共用）。 */
import type { Point } from "./annotationModel";
import { selectionBounds, type SelectionShape } from "./selectionShape";

function tracePolygonPath(ctx: CanvasRenderingContext2D, points: Point[], cornerRadius: number): void {
  const n = points.length;
  if (n === 0) return;
  if (n < 3 || cornerRadius <= 0.5) {
    ctx.moveTo(points[0].x, points[0].y);
    for (let i = 1; i < n; i += 1) ctx.lineTo(points[i].x, points[i].y);
    ctx.closePath();
    return;
  }
  const corners = points.map((cur, i) => {
    const prev = points[(i - 1 + n) % n];
    const next = points[(i + 1) % n];
    const dPrev = Math.hypot(cur.x - prev.x, cur.y - prev.y);
    const dNext = Math.hypot(next.x - cur.x, next.y - cur.y);
    const cut = Math.min(cornerRadius, dPrev / 2, dNext / 2);
    if (dPrev <= 0.001 || dNext <= 0.001 || cut <= 0.01) {
      return { in: { x: cur.x, y: cur.y }, out: { x: cur.x, y: cur.y } };
    }
    return {
      in: { x: cur.x + ((prev.x - cur.x) * cut) / dPrev, y: cur.y + ((prev.y - cur.y) * cut) / dPrev },
      out: { x: cur.x + ((next.x - cur.x) * cut) / dNext, y: cur.y + ((next.y - cur.y) * cut) / dNext },
    };
  });
  ctx.moveTo(corners[0].out.x, corners[0].out.y);
  for (let i = 1; i < n; i += 1) {
    ctx.lineTo(corners[i].in.x, corners[i].in.y);
    ctx.quadraticCurveTo(points[i].x, points[i].y, corners[i].out.x, corners[i].out.y);
  }
  ctx.lineTo(corners[0].in.x, corners[0].in.y);
  ctx.quadraticCurveTo(points[0].x, points[0].y, corners[0].out.x, corners[0].out.y);
  ctx.closePath();
}

/** 按选区形状描出画布路径（调用方负责 beginPath / clip / stroke）。 */
export function traceSelectionPath(ctx: CanvasRenderingContext2D, shape: SelectionShape): void {
  if (shape.kind === "rect") {
    const { x, y, width: w, height: h } = shape.rect;
    const r = Math.min(Math.max(0, shape.cornerRadius), w / 2, h / 2);
    if (r <= 0.5) {
      ctx.rect(x, y, w, h);
      return;
    }
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
    return;
  }
  if (shape.kind === "ellipse") {
    const b = shape.rect;
    ctx.ellipse(
      b.x + b.width / 2,
      b.y + b.height / 2,
      Math.max(b.width / 2, 0.001),
      Math.max(b.height / 2, 0.001),
      0,
      0,
      Math.PI * 2,
    );
    return;
  }
  tracePolygonPath(ctx, shape.points, shape.cornerRadius);
}

export function drawShapeBorder(
  ctx: CanvasRenderingContext2D,
  shape: SelectionShape,
  scale: number,
  color: string,
): void {
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(1.5, 2 * scale);
  ctx.beginPath();
  traceSelectionPath(ctx, shape);
  ctx.stroke();
  ctx.restore();
}

/** 在外接矩形上绘制 8 个拖拽缩放控制点（仅编辑画面可见）。 */
export function drawSelectionHandles(
  ctx: CanvasRenderingContext2D,
  shape: SelectionShape,
  scale: number,
  color: string,
): void {
  const b = selectionBounds(shape);
  if (b.width <= 0 || b.height <= 0) return;
  const midX = b.x + b.width / 2;
  const midY = b.y + b.height / 2;
  const points: Point[] = [
    { x: b.x, y: b.y },
    { x: midX, y: b.y },
    { x: b.x + b.width, y: b.y },
    { x: b.x + b.width, y: midY },
    { x: b.x + b.width, y: b.y + b.height },
    { x: midX, y: b.y + b.height },
    { x: b.x, y: b.y + b.height },
    { x: b.x, y: midY },
  ];
  const half = Math.max(3, 4 * scale);
  ctx.save();
  ctx.fillStyle = "#ffffff";
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(1, 1.5 * scale);
  for (const p of points) {
    ctx.fillRect(p.x - half, p.y - half, half * 2, half * 2);
    ctx.strokeRect(p.x - half, p.y - half, half * 2, half * 2);
  }
  ctx.restore();
}

/** 绘制多边形绘制中的顶点、边与光标预览线。 */
export function drawPolygonDraft(
  ctx: CanvasRenderingContext2D,
  points: Point[],
  hover: Point | null,
  scale: number,
  color: string,
): void {
  if (points.length === 0) return;
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(1.5, 2 * scale);
  ctx.setLineDash([6 * scale, 4 * scale]);
  ctx.beginPath();
  ctx.moveTo(points[0].x, points[0].y);
  for (let i = 1; i < points.length; i += 1) ctx.lineTo(points[i].x, points[i].y);
  if (hover) ctx.lineTo(hover.x, hover.y);
  if (points.length >= 2) {
    const target = hover ?? points[0];
    ctx.lineTo(target.x, target.y);
    ctx.lineTo(points[0].x, points[0].y);
  }
  ctx.stroke();
  ctx.setLineDash([]);
  const half = Math.max(2.5, 3.5 * scale);
  ctx.fillStyle = "#ffffff";
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(1, 1.5 * scale);
  for (const p of points) {
    ctx.fillRect(p.x - half, p.y - half, half * 2, half * 2);
    ctx.strokeRect(p.x - half, p.y - half, half * 2, half * 2);
  }
  ctx.restore();
}
