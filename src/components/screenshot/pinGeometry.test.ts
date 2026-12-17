import { describe, expect, it } from "vitest";
import {
  anchoredZoomPosition,
  centeredResizePosition,
  clampPinZoom,
  MAX_PIN_ZOOM,
  MIN_PIN_ZOOM,
  nextPinZoom,
  zoomPercent,
  zoomScaleFromWidth,
  zoomedSize,
} from "./pinGeometry";

describe("贴图缩放几何", () => {
  it("滚轮每格按 1.1 倍缩放并限制在 20%–600%", () => {
    expect(nextPinZoom(1, -100)).toBeCloseTo(1.1, 5);
    expect(nextPinZoom(1, 100)).toBeCloseTo(1 / 1.1, 5);
    expect(nextPinZoom(MAX_PIN_ZOOM, -100)).toBe(MAX_PIN_ZOOM);
    expect(nextPinZoom(MIN_PIN_ZOOM, 100)).toBe(MIN_PIN_ZOOM);
    expect(nextPinZoom(1, 0)).toBe(1);
    expect(clampPinZoom(0)).toBe(1);
  });

  it("缩放百分比按四舍五入显示", () => {
    expect(zoomPercent(1)).toBe(100);
    expect(zoomPercent(0.723)).toBe(72);
    expect(zoomPercent(1.256)).toBe(126);
  });

  it("按原始像素与比例计算窗口物理尺寸", () => {
    expect(zoomedSize({ width: 1000, height: 500 }, 0.75)).toEqual({ width: 750, height: 375 });
    expect(zoomedSize({ width: 1000, height: 500 }, 0.0001)).toEqual({ width: 1, height: 1 });
  });

  it("按窗口物理宽度反推缩放比例并夹取", () => {
    expect(zoomScaleFromWidth(1500, 2000)).toBe(0.75);
    expect(zoomScaleFromWidth(8000, 1000)).toBe(MAX_PIN_ZOOM);
    expect(zoomScaleFromWidth(10, 1000)).toBe(MIN_PIN_ZOOM);
    expect(zoomScaleFromWidth(100, 0)).toBe(1);
  });

  it("以光标为锚点缩放时保持光标下的图片点不动", () => {
    // 窗口在 (100, 100)，当前 400x200；光标在窗口内 (300, 100)，即中心点 (400, 200) 屏幕坐标。
    const next = zoomedSize({ width: 400, height: 200 }, 2);
    const pos = anchoredZoomPosition({ x: 100, y: 100 }, { width: 400, height: 200 }, { x: 300, y: 100 }, next);
    // 变换后窗口内同一比例位置仍对准屏幕 (400, 200)。
    const anchorX = pos.x + (300 / 400) * next.width;
    const anchorY = pos.y + (100 / 200) * next.height;
    expect(anchorX).toBeCloseTo(400, 0);
    expect(anchorY).toBeCloseTo(200, 0);
  });

  it("恢复预览大小时保持窗口中心不动", () => {
    const pos = centeredResizePosition({ x: 100, y: 50 }, { width: 800, height: 400 }, { width: 400, height: 200 });
    expect(pos).toEqual({ x: 300, y: 150 });
    expect(pos.x + 400 / 2).toBeCloseTo(100 + 800 / 2, 0);
    expect(pos.y + 200 / 2).toBeCloseTo(50 + 400 / 2, 0);
  });
});
