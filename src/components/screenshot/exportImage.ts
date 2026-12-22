import { annotationBounds, type Annotation, type Rect } from "./annotationModel";
import type { VideoMosaic } from "./api";
import { drawAnnotation } from "./render";
import { traceSelectionPath } from "./selectionRender";
import type { SelectionShape } from "./selectionShape";

/**
 * 把冻结帧的选区内画面与全部标注合成为 PNG。
 * 标注坐标与选区均使用显示器物理像素；导出的图片尺寸即选区物理尺寸。
 * 传入 `mask` 时按选区形状裁剪，形状外（圆角/椭圆/多边形）保留透明。
 */
export function renderSelectionPng(
  bg: CanvasImageSource,
  crop: Rect,
  annotations: Annotation[],
  mask?: SelectionShape | null,
): string {
  const width = Math.max(1, Math.round(crop.width));
  const height = Math.max(1, Math.round(crop.height));
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建导出画布");
  ctx.imageSmoothingEnabled = false;
  ctx.save();
  ctx.translate(-crop.x, -crop.y);
  if (mask) {
    ctx.beginPath();
    traceSelectionPath(ctx, mask);
    ctx.clip();
  }
  ctx.drawImage(bg, crop.x, crop.y, crop.width, crop.height, crop.x, crop.y, width, height);
  for (const ann of annotations) {
    drawAnnotation(ctx, ann, bg);
  }
  ctx.restore();
  const dataUrl = canvas.toDataURL("image/png");
  const comma = dataUrl.indexOf(",");
  if (comma < 0) throw new Error("导出 PNG 失败");
  return dataUrl.slice(comma + 1);
}

export interface VideoOverlay {
  /** 透明底标注层 PNG（尺寸为录像输出像素）。 */
  pngBase64: string;
  /** 马赛克区域（输出像素坐标，由后端逐帧应用到录制帧）。 */
  mosaics: VideoMosaic[];
}

/**
 * 生成录像标注层：按录像输出尺寸绘制非马赛克标注，透明底便于后端逐帧叠加；
 * 马赛克单独返回矩形列表（画布绘制顺序上视觉一致，后端先马赛克再叠加标注层）。
 */
export function renderVideoOverlay(
  width: number,
  height: number,
  crop: Rect,
  annotations: Annotation[],
  anchor: CanvasImageSource,
): VideoOverlay {
  const outW = Math.max(1, Math.round(width));
  const outH = Math.max(1, Math.round(height));
  const canvas = document.createElement("canvas");
  canvas.width = outW;
  canvas.height = outH;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建导出画布");
  const sx = crop.width > 0 ? outW / crop.width : 1;
  const sy = crop.height > 0 ? outH / crop.height : 1;
  const mosaics: VideoMosaic[] = [];
  for (const ann of annotations) {
    if (ann.kind === "mosaic") {
      const b = annotationBounds(ann);
      const x = Math.max(0, Math.round((b.x - crop.x) * sx));
      const y = Math.max(0, Math.round((b.y - crop.y) * sy));
      const w = Math.round(b.width * sx);
      const h = Math.round(b.height * sy);
      if (w > 0 && h > 0 && x < outW && y < outH) {
        const block = Math.max(2, Math.round((ann.mosaicSize ?? 12) * ((sx + sy) / 2)));
        mosaics.push({
          x,
          y,
          width: Math.min(w, outW - x),
          height: Math.min(h, outH - y),
          block,
        });
      }
      continue;
    }
    ctx.save();
    ctx.setTransform(sx, 0, 0, sy, -crop.x * sx, -crop.y * sy);
    drawAnnotation(ctx, ann, anchor);
    ctx.restore();
  }
  const dataUrl = canvas.toDataURL("image/png");
  const comma = dataUrl.indexOf(",");
  if (comma < 0) throw new Error("导出 PNG 失败");
  return { pngBase64: dataUrl.slice(comma + 1), mosaics };
}
