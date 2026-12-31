/** 贴图窗口缩放计算（纯函数，便于单测）：缩放比例相对图片原始物理像素尺寸。 */
export interface Size {
  width: number;
  height: number;
}

export interface Point2D {
  x: number;
  y: number;
}

export const MIN_PIN_ZOOM = 0.2;
export const MAX_PIN_ZOOM = 6;
export const PIN_ZOOM_STEP = 1.1;

export function clampPinZoom(scale: number): number {
  if (!Number.isFinite(scale) || scale <= 0) return 1;
  return Math.min(MAX_PIN_ZOOM, Math.max(MIN_PIN_ZOOM, scale));
}

/** 滚轮缩放：deltaY < 0 放大，否则缩小，每格按 1.1 倍并限制在 20%–600%。 */
export function nextPinZoom(current: number, deltaY: number): number {
  if (deltaY === 0) return current;
  const factor = deltaY < 0 ? PIN_ZOOM_STEP : 1 / PIN_ZOOM_STEP;
  return clampPinZoom(current * factor);
}

/** 缩放后窗口的物理像素尺寸（按图片原始像素 × 缩放比例，保持宽高比）。 */
export function zoomedSize(natural: Size, scale: number): Size {
  return {
    width: Math.max(1, Math.round(natural.width * scale)),
    height: Math.max(1, Math.round(natural.height * scale)),
  };
}

/** 按窗口物理宽度计算当前缩放比例（100% = 1 图片像素占 1 物理像素）。 */
export function zoomScaleFromWidth(windowPhysicalWidth: number, naturalWidth: number): number {
  if (naturalWidth <= 0) return 1;
  return clampPinZoom(windowPhysicalWidth / naturalWidth);
}

export function zoomPercent(scale: number): number {
  return Math.round(scale * 100);
}

/**
 * 缩放时保持光标下的图片点不动，返回窗口新的物理左上角坐标。
 * `pointer` 是光标相对窗口左上角的物理偏移。
 */
export function anchoredZoomPosition(
  position: Point2D,
  currentSize: Size,
  pointer: Point2D,
  nextSize: Size,
): Point2D {
  const fx = currentSize.width > 0 ? pointer.x / currentSize.width : 0.5;
  const fy = currentSize.height > 0 ? pointer.y / currentSize.height : 0.5;
  return {
    x: Math.round(position.x + pointer.x - fx * nextSize.width),
    y: Math.round(position.y + pointer.y - fy * nextSize.height),
  };
}

/** 以窗口中心为锚点调整大小时新的左上角坐标（用于恢复预览大小）。 */
export function centeredResizePosition(
  position: Point2D,
  currentSize: Size,
  nextSize: Size,
): Point2D {
  return {
    x: Math.round(position.x + (currentSize.width - nextSize.width) / 2),
    y: Math.round(position.y + (currentSize.height - nextSize.height) / 2),
  };
}

/** 贴图窗口可见区域：内容未溢出时与内容同大，溢出时限制在显示器工作区内。 */
export function capPinWindowSize(content: Size, work: Size): Size {
  return {
    width: Math.max(1, Math.min(content.width, Math.max(1, Math.round(work.width)))),
    height: Math.max(1, Math.min(content.height, Math.max(1, Math.round(work.height)))),
  };
}

/** 把内容平移量夹在可见范围内：0 表示内容左上角对齐窗口左上角，负值表示向右下滚动。 */
export function clampPinPan(pan: Point2D, view: Size, content: Size): Point2D {
  const minX = Math.min(0, view.width - content.width);
  const minY = Math.min(0, view.height - content.height);
  return {
    x: Math.min(0, Math.max(minX, Math.round(pan.x))),
    y: Math.min(0, Math.max(minY, Math.round(pan.y))),
  };
}

/** 缩放后保持光标下的内容点不动时新的内容平移量（未夹取）。 */
export function anchoredZoomPan(
  pan: Point2D,
  currentContent: Size,
  pointer: Point2D,
  nextContent: Size,
): Point2D {
  const fx = currentContent.width > 0 ? (pointer.x - pan.x) / currentContent.width : 0;
  const fy = currentContent.height > 0 ? (pointer.y - pan.y) / currentContent.height : 0;
  return {
    x: Math.round(pointer.x - fx * nextContent.width),
    y: Math.round(pointer.y - fy * nextContent.height),
  };
}
