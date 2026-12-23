// 桌面组件拖动吸附：把被拖组件与屏幕工作区、其它可见组件的边缘/中线对齐。
// 纯函数便于单测；坐标为物理像素（与组件布局一致）。
export interface SnapRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** 吸附阈值（逻辑像素，调用方按 devicePixelRatio 换算为物理像素）。 */
export const SNAP_THRESHOLD = 8;

interface AxisBox {
  start: number;
  size: number;
}

function nearestDelta(pos: number, size: number, targets: AxisBox[], threshold: number): number {
  const anchors = [pos, pos + size / 2, pos + size];
  let best = 0;
  let bestDistance = threshold + 1;
  for (const anchor of anchors) {
    for (const target of targets) {
      const targetAnchors = [
        target.start,
        target.start + target.size / 2,
        target.start + target.size,
      ];
      for (const targetPos of targetAnchors) {
        const delta = targetPos - anchor;
        const distance = Math.abs(delta);
        if (distance <= threshold && distance < bestDistance) {
          bestDistance = distance;
          best = delta;
        }
      }
    }
  }
  return best;
}

/** 计算拖动中矩形的吸附后左上角坐标；bounds 可为空（仅与其它组件对齐）。 */
export function snapWidgetMove(
  rect: SnapRect,
  others: SnapRect[],
  bounds: SnapRect | null,
  threshold = SNAP_THRESHOLD,
): { x: number; y: number } {
  const boxes = bounds ? [...others, bounds] : others;
  const xTargets = boxes.map((box) => ({ start: box.x, size: box.width }));
  const yTargets = boxes.map((box) => ({ start: box.y, size: box.height }));
  const dx = nearestDelta(rect.x, rect.width, xTargets, threshold);
  const dy = nearestDelta(rect.y, rect.height, yTargets, threshold);
  return { x: Math.round(rect.x + dx), y: Math.round(rect.y + dy) };
}
