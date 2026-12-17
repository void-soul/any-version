import { describe, expect, it } from "vitest";
import {
  MAGNIFIER_GRID_HEIGHT,
  MAGNIFIER_GRID_WIDTH,
  MAGNIFIER_MARGIN,
  MAGNIFIER_OFFSET,
  clampPhysicalPoint,
  magnifierPlacement,
} from "./colorMagnifier";

describe("color magnifier geometry", () => {
  it("网格为 11×9 格、每格 12px", () => {
    expect(MAGNIFIER_GRID_WIDTH).toBe(132);
    expect(MAGNIFIER_GRID_HEIGHT).toBe(108);
  });

  it("物理像素坐标取整并夹取到画面内", () => {
    expect(clampPhysicalPoint({ x: 12.9, y: 5.2 }, 100, 80)).toEqual({ x: 12, y: 5 });
    expect(clampPhysicalPoint({ x: -4, y: -0.5 }, 100, 80)).toEqual({ x: 0, y: 0 });
    expect(clampPhysicalPoint({ x: 999, y: 999 }, 100, 80)).toEqual({ x: 99, y: 79 });
    expect(clampPhysicalPoint({ x: 5, y: 5 }, 0, 0)).toEqual({ x: 0, y: 0 });
  });

  it("放大镜默认在光标右下偏移 18px", () => {
    const pos = magnifierPlacement({ x: 100, y: 100 }, { w: 176, h: 190 }, { w: 1920, h: 1080 });
    expect(pos).toEqual({ x: 100 + MAGNIFIER_OFFSET, y: 100 + MAGNIFIER_OFFSET });
  });

  it("右侧放不下翻到左侧，底部放不下翻到上侧", () => {
    const panel = { w: 176, h: 190 };
    const right = magnifierPlacement({ x: 1800, y: 100 }, panel, { w: 1920, h: 1080 });
    expect(right.x).toBe(1800 - MAGNIFIER_OFFSET - panel.w);
    expect(right.y).toBe(100 + MAGNIFIER_OFFSET);
    const corner = magnifierPlacement({ x: 1900, y: 1060 }, panel, { w: 1920, h: 1080 });
    expect(corner.x).toBe(1900 - MAGNIFIER_OFFSET - panel.w);
    expect(corner.y).toBe(1060 - MAGNIFIER_OFFSET - panel.h);
  });

  it("翻转后仍超出视口时夹取并至少留出边距", () => {
    const panel = { w: 176, h: 190 };
    const tiny = magnifierPlacement({ x: 2, y: 2 }, panel, { w: 160, h: 170 });
    expect(tiny).toEqual({ x: MAGNIFIER_MARGIN, y: MAGNIFIER_MARGIN });
    const nearTopLeft = magnifierPlacement({ x: 0, y: 0 }, panel, { w: 1920, h: 1080 });
    expect(nearTopLeft).toEqual({ x: MAGNIFIER_OFFSET, y: MAGNIFIER_OFFSET });
  });
});
