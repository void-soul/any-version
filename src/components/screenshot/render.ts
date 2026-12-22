import { annotationBounds, numberRadius, type Annotation, type Point, type Rect } from "./annotationModel";
import { arrowShaft } from "./arrowGeometry";
import { arrowHandlePoints } from "./arrowModel";
import { selectionBounds, type SelectionShape } from "./selectionShape";
import {
  drawPolygonDraft,
  drawShapeBorder,
  traceSelectionPath,
} from "./selectionRender";
import type { LocalWindow } from "./selectionGeometry";

export const ACCENT = "#38bdf8";
const DIM = "rgba(0, 0, 0, 0.42)";

function fontFamily(): string {
  return '"Microsoft YaHei", "Segoe UI", sans-serif';
}

function drawText(ctx: CanvasRenderingContext2D, ann: Annotation): void {
  const p = ann.points[0];
  if (!p) return;
  const fontSize = ann.fontSize ?? 20;
  const text = ann.text ?? "";
  if (!text) return;
  ctx.save();
  ctx.font = `${fontSize}px ${fontFamily()}`;
  ctx.textBaseline = "top";
  ctx.textAlign = "left";
  ctx.lineJoin = "round";
  ctx.lineWidth = Math.max(2, fontSize * 0.16);
  ctx.strokeStyle = "rgba(0, 0, 0, 0.55)";
  ctx.strokeText(text, p.x, p.y);
  ctx.fillStyle = ann.color;
  ctx.fillText(text, p.x, p.y);
  ctx.restore();
}

function drawNumberArrow(
  ctx: CanvasRenderingContext2D,
  center: Point,
  target: Point,
  radius: number,
  strokeWidth: number,
): void {
  const dx = target.x - center.x;
  const dy = target.y - center.y;
  const dist = Math.hypot(dx, dy);
  if (dist <= radius + 1) return;
  const angle = Math.atan2(dy, dx);
  const startGap = radius + Math.max(2, strokeWidth * 0.4);
  const startX = center.x + Math.cos(angle) * startGap;
  const startY = center.y + Math.sin(angle) * startGap;
  const head = Math.max(12, strokeWidth * 4.5);
  const baseX = target.x - Math.cos(angle) * head * 0.85;
  const baseY = target.y - Math.sin(angle) * head * 0.85;
  ctx.beginPath();
  ctx.moveTo(startX, startY);
  ctx.lineTo(baseX, baseY);
  ctx.stroke();
  ctx.beginPath();
  ctx.moveTo(target.x, target.y);
  ctx.lineTo(target.x - head * Math.cos(angle - Math.PI / 6), target.y - head * Math.sin(angle - Math.PI / 6));
  ctx.lineTo(target.x - head * Math.cos(angle + Math.PI / 6), target.y - head * Math.sin(angle + Math.PI / 6));
  ctx.closePath();
  ctx.fill();
}

function drawNumber(ctx: CanvasRenderingContext2D, ann: Annotation): void {
  const p = ann.points[0];
  if (!p) return;
  const radius = numberRadius(ann);
  const fontSize = ann.fontSize ?? 24;
  ctx.save();
  const target = ann.points[1];
  if (target) {
    ctx.strokeStyle = ann.color;
    ctx.fillStyle = ann.color;
    ctx.lineWidth = Math.max(1, ann.strokeWidth);
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    drawNumberArrow(ctx, p, target, radius, Math.max(1, ann.strokeWidth));
  }
  ctx.beginPath();
  ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
  ctx.fillStyle = ann.color;
  ctx.fill();
  ctx.lineWidth = Math.max(1.5, fontSize * 0.1);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.92)";
  ctx.stroke();
  ctx.fillStyle = "#ffffff";
  ctx.font = `700 ${Math.round(fontSize * 0.9)}px ${fontFamily()}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(String(ann.number ?? ""), p.x, p.y + fontSize * 0.04);
  ctx.restore();
}

function drawMosaic(ctx: CanvasRenderingContext2D, bg: CanvasImageSource, rect: Rect, block: number): void {
  const width = Math.max(1, Math.round(rect.width));
  const height = Math.max(1, Math.round(rect.height));
  const cell = Math.max(2, Math.round(block));
  const bw = Math.max(1, Math.ceil(width / cell));
  const bh = Math.max(1, Math.ceil(height / cell));
  const off = document.createElement("canvas");
  off.width = bw;
  off.height = bh;
  const octx = off.getContext("2d");
  if (!octx) return;
  octx.imageSmoothingEnabled = true;
  octx.drawImage(bg, rect.x, rect.y, rect.width, rect.height, 0, 0, bw, bh);
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(off, 0, 0, bw, bh, rect.x, rect.y, width, height);
  ctx.restore();
}

function drawTwoPointShape(ctx: CanvasRenderingContext2D, ann: Annotation): void {
  const [a, b] = ann.points;
  if (!a || !b) return;
  const rect = annotationBounds(ann);
  ctx.save();
  ctx.strokeStyle = ann.color;
  ctx.fillStyle = ann.color;
  ctx.lineWidth = Math.max(1, ann.strokeWidth);
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  if (ann.kind === "rect") {
    ctx.strokeRect(rect.x, rect.y, rect.width, rect.height);
  } else if (ann.kind === "ellipse") {
    ctx.beginPath();
    ctx.ellipse(
      rect.x + rect.width / 2,
      rect.y + rect.height / 2,
      Math.max(rect.width / 2, 0.5),
      Math.max(rect.height / 2, 0.5),
      0,
      0,
      Math.PI * 2,
    );
    ctx.stroke();
  } else if (ann.kind === "line") {
    ctx.beginPath();
    ctx.moveTo(a.x, a.y);
    ctx.lineTo(b.x, b.y);
    ctx.stroke();
  } else if (ann.kind === "arrow") {
    const head = Math.max(12, ann.strokeWidth * 4.5);
    const shaft = arrowShaft(ann, head * 0.85);
    ctx.beginPath();
    ctx.moveTo(shaft.start.x, shaft.start.y);
    if (shaft.control) {
      ctx.quadraticCurveTo(shaft.control.x, shaft.control.y, shaft.end.x, shaft.end.y);
    } else {
      ctx.lineTo(shaft.end.x, shaft.end.y);
    }
    if (ann.dashed) {
      const dash = Math.max(6, ann.strokeWidth * 3);
      ctx.setLineDash([dash, dash * 0.75]);
    }
    ctx.stroke();
    ctx.setLineDash([]);
    const angle = shaft.headAngle;
    ctx.beginPath();
    ctx.moveTo(b.x, b.y);
    ctx.lineTo(b.x - head * Math.cos(angle - Math.PI / 6), b.y - head * Math.sin(angle - Math.PI / 6));
    ctx.lineTo(b.x - head * Math.cos(angle + Math.PI / 6), b.y - head * Math.sin(angle + Math.PI / 6));
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();
}

/** 绘制单个标注（显示与导出共用；坐标系为显示器物理像素）。 */
export function drawAnnotation(
  ctx: CanvasRenderingContext2D,
  ann: Annotation,
  bg: CanvasImageSource,
): void {
  switch (ann.kind) {
    case "rect":
    case "ellipse":
    case "arrow":
    case "line":
      drawTwoPointShape(ctx, ann);
      break;
    case "pen": {
      if (ann.points.length === 0) return;
      ctx.save();
      ctx.strokeStyle = ann.color;
      ctx.lineWidth = Math.max(1, ann.strokeWidth);
      ctx.lineJoin = "round";
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(ann.points[0].x, ann.points[0].y);
      for (let i = 1; i < ann.points.length; i += 1) {
        ctx.lineTo(ann.points[i].x, ann.points[i].y);
      }
      if (ann.points.length === 1) {
        ctx.lineTo(ann.points[0].x + 0.01, ann.points[0].y);
      }
      ctx.stroke();
      ctx.restore();
      break;
    }
    case "mosaic":
      drawMosaic(ctx, bg, annotationBounds(ann), ann.mosaicSize ?? 12);
      break;
    case "text":
      drawText(ctx, ann);
      break;
    case "number":
      drawNumber(ctx, ann);
      break;
    default:
      break;
  }
}

function drawHoverWindow(ctx: CanvasRenderingContext2D, win: LocalWindow, scale: number): void {
  ctx.save();
  ctx.strokeStyle = ACCENT;
  ctx.lineWidth = Math.max(2, 2.5 * scale);
  ctx.setLineDash([8 * scale, 5 * scale]);
  ctx.strokeRect(win.rect.x, win.rect.y, win.rect.width, win.rect.height);
  ctx.setLineDash([]);
  const fontSize = Math.round(13 * scale);
  const label = win.title.length > 48 ? `${win.title.slice(0, 48)}…` : win.title;
  ctx.font = `${fontSize}px ${fontFamily()}`;
  const textWidth = ctx.measureText(label).width;
  const pad = 6 * scale;
  const boxW = textWidth + pad * 2;
  const boxH = fontSize + pad * 1.6;
  const x = Math.max(0, win.rect.x) + 4 * scale;
  const labelY = Math.max(0, win.rect.y) + 4 * scale;
  ctx.fillStyle = "rgba(15, 23, 42, 0.88)";
  ctx.fillRect(x, labelY, boxW, boxH);
  ctx.fillStyle = "#e2e8f0";
  ctx.textBaseline = "middle";
  ctx.fillText(label, x + pad, labelY + boxH / 2);
  ctx.restore();
}

function fillDim(ctx: CanvasRenderingContext2D, width: number, height: number): void {
  ctx.save();
  ctx.fillStyle = DIM;
  ctx.fillRect(0, 0, width, height);
  ctx.restore();
}

export interface SelectSceneOptions {
  width: number;
  height: number;
  bg: CanvasImageSource;
  selection: SelectionShape | null;
  hovered: LocalWindow | null;
  scale: number;
  /** 多边形绘制中的顶点与光标预览点。 */
  polygonDraft?: Point[];
  polygonHover?: Point | null;
}

/** 选择阶段的画面：冻结帧 + 暗化遮罩 + 选区形状 / 悬停窗口高亮 / 多边形草稿。 */
export function drawSelectScene(ctx: CanvasRenderingContext2D, opts: SelectSceneOptions): void {
  const { width, height, bg, selection, hovered, scale, polygonDraft = [], polygonHover = null } = opts;
  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(bg, 0, 0, width, height);
  ctx.save();
  ctx.fillStyle = DIM;
  const bounds = selection ? selectionBounds(selection) : null;
  if (selection && bounds && bounds.width > 0 && bounds.height > 0) {
    // 全屏暗化后按选区形状裁剪并清晰重绘冻结帧（圆角/椭圆/多边形外部保持暗化）。
    ctx.fillRect(0, 0, width, height);
    ctx.restore();
    ctx.save();
    ctx.beginPath();
    traceSelectionPath(ctx, selection);
    ctx.clip();
    ctx.drawImage(bg, 0, 0, width, height);
    ctx.restore();
    drawShapeBorder(ctx, selection, scale, ACCENT);
  } else {
    ctx.fillRect(0, 0, width, height);
    ctx.restore();
    if (hovered) drawHoverWindow(ctx, hovered, scale);
  }
  if (polygonDraft.length > 0) drawPolygonDraft(ctx, polygonDraft, polygonHover, scale, ACCENT);
}

export interface AnnotateSceneOptions {
  width: number;
  height: number;
  bg: CanvasImageSource;
  crop: Rect;
  annotations: Annotation[];
  draft: Annotation | null;
  selectedId: number | null;
  scale: number;
  /** 选区形状遮罩：提供时按形状裁剪底图与标注并沿形状描边；缺省按矩形选区。 */
  shape?: SelectionShape | null;
}

/** 标注阶段画面：选区清晰、选区外暗化，绘制全部标注、草稿与选中框；提供形状时裁剪到选区形状内。 */
export function drawAnnotateScene(ctx: CanvasRenderingContext2D, opts: AnnotateSceneOptions): void {
  const { width, height, bg, crop, annotations, draft, selectedId, scale, shape = null } = opts;
  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(bg, 0, 0, width, height);
  fillDim(ctx, width, height);
  ctx.save();
  if (shape) {
    ctx.beginPath();
    traceSelectionPath(ctx, shape);
    ctx.clip();
    ctx.drawImage(bg, 0, 0, width, height);
  } else {
    ctx.drawImage(bg, crop.x, crop.y, crop.width, crop.height, crop.x, crop.y, crop.width, crop.height);
  }
  for (const ann of annotations) {
    drawAnnotation(ctx, ann, bg);
    if (ann.id === selectedId) {
      const b = annotationBounds(ann);
      const pad = 4 * scale;
      ctx.save();
      ctx.strokeStyle = ACCENT;
      ctx.lineWidth = Math.max(1, 1.5 * scale);
      ctx.setLineDash([6 * scale, 4 * scale]);
      ctx.strokeRect(b.x - pad, b.y - pad, b.width + pad * 2, b.height + pad * 2);
      ctx.setLineDash([]);
      if (ann.kind === "arrow") {
        // 箭头端点（方形）与曲线控制点（圆形）手柄，仅编辑画面可见。
        const size = Math.max(5, 6 * scale);
        ctx.fillStyle = ACCENT;
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = Math.max(1, 1.2 * scale);
        for (const handle of arrowHandlePoints(ann)) {
          if (handle.control) {
            ctx.beginPath();
            ctx.arc(handle.point.x, handle.point.y, size, 0, Math.PI * 2);
            ctx.fill();
            ctx.stroke();
          } else {
            ctx.fillRect(handle.point.x - size, handle.point.y - size, size * 2, size * 2);
            ctx.strokeRect(handle.point.x - size, handle.point.y - size, size * 2, size * 2);
          }
        }
      }
      ctx.restore();
    }
  }
  if (draft) drawAnnotation(ctx, draft, bg);
  ctx.restore();
  if (shape) {
    drawShapeBorder(ctx, shape, scale, ACCENT);
  } else {
    ctx.save();
    ctx.strokeStyle = ACCENT;
    ctx.lineWidth = Math.max(1.5, 2 * scale);
    ctx.strokeRect(crop.x, crop.y, crop.width, crop.height);
    ctx.restore();
  }
}

/** 选区角落外侧的尺寸提示（物理像素）。 */
export function drawSizeLabel(
  ctx: CanvasRenderingContext2D,
  rect: Rect,
  canvasWidth: number,
  canvasHeight: number,
  scale: number,
): void {
  const text = `${Math.round(rect.width)} × ${Math.round(rect.height)}`;
  const fontSize = Math.round(12 * scale);
  ctx.save();
  ctx.font = `${fontSize}px ${fontFamily()}`;
  const padX = 6 * scale;
  const padY = 4 * scale;
  const textW = ctx.measureText(text).width;
  const boxW = textW + padX * 2;
  const boxH = fontSize + padY * 2;
  let x = rect.x;
  let y = rect.y + rect.height + 6 * scale;
  if (y + boxH > canvasHeight) y = rect.y - boxH - 6 * scale;
  if (y < 0) y = rect.y + 6 * scale;
  x = Math.min(Math.max(0, x), Math.max(0, canvasWidth - boxW));
  ctx.fillStyle = "rgba(15, 23, 42, 0.85)";
  ctx.fillRect(x, y, boxW, boxH);
  ctx.fillStyle = "#e2e8f0";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x + padX, y + boxH / 2);
  ctx.restore();
}

/** 把客户端坐标换算为显示器物理像素坐标。 */
export function clientToPhysical(
  event: { clientX: number; clientY: number },
  canvas: HTMLCanvasElement,
): Point {
  const rect = canvas.getBoundingClientRect();
  const sx = rect.width > 0 ? canvas.width / rect.width : 1;
  const sy = rect.height > 0 ? canvas.height / rect.height : 1;
  return {
    x: (event.clientX - rect.left) * sx,
    y: (event.clientY - rect.top) * sy,
  };
}
