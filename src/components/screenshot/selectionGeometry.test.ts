import { describe, expect, it } from "vitest";
import {
  clampRect,
  intersectRect,
  localWindowRects,
  normalizeRect,
  pickWindowAt,
  rectFromPoints,
  toolbarPlacement,
} from "./selectionGeometry";

describe("selection geometry", () => {
  it("normalizeRect 支持任意方向的拖拽", () => {
    expect(normalizeRect({ x: 50, y: 40 }, { x: 10, y: 80 })).toEqual({ x: 10, y: 40, width: 40, height: 40 });
  });

  it("rectFromPoints 把选区夹取到显示器范围内", () => {
    expect(rectFromPoints({ x: -20, y: 10 }, { x: 200, y: 30 }, 100, 100)).toEqual({
      x: 0,
      y: 10,
      width: 100,
      height: 20,
    });
    expect(clampRect({ x: 90, y: 90, width: 50, height: 50 }, 100, 100)).toEqual({
      x: 90,
      y: 90,
      width: 10,
      height: 10,
    });
  });

  it("intersectRect 无交集时返回 null", () => {
    expect(intersectRect({ x: 0, y: 0, width: 10, height: 10 }, { x: 10, y: 0, width: 10, height: 10 })).toBeNull();
    expect(intersectRect({ x: 0, y: 0, width: 10, height: 10 }, { x: 5, y: 5, width: 10, height: 10 })).toEqual({
      x: 5,
      y: 5,
      width: 5,
      height: 5,
    });
  });

  it("窗口矩形换算为显示器局部坐标并裁剪到显示器内", () => {
    const monitor = { x: 1920, y: 0, width: 1920, height: 1080 };
    const local = localWindowRects(
      [
        { title: "跨屏窗口", x: 1820, y: 100, width: 400, height: 300 },
        { title: "另一屏窗口", x: 0, y: 0, width: 800, height: 600 },
        { title: "极小残余", x: 1910, y: 0, width: 4, height: 600 },
      ],
      monitor,
    );
    expect(local).toEqual([{ title: "跨屏窗口", rect: { x: 0, y: 100, width: 300, height: 300 } }]);
  });

  it("pickWindowAt 返回 Z 序最上层的命中窗口", () => {
    const windows = [
      { title: "顶层小窗", rect: { x: 20, y: 20, width: 100, height: 100 } },
      { title: "底层大窗", rect: { x: 0, y: 0, width: 1000, height: 1000 } },
    ];
    expect(pickWindowAt(windows, { x: 50, y: 50 })?.title).toBe("顶层小窗");
    expect(pickWindowAt(windows, { x: 500, y: 500 })?.title).toBe("底层大窗");
    expect(pickWindowAt([], { x: 1, y: 1 })).toBeNull();
  });

  it("工具栏上下两行都能放进视口：优先下方，放不下放到上方", () => {
    const crop = { x: 100, y: 100, width: 200, height: 120 };
    const below = toolbarPlacement(crop, 1, { w: 800, h: 600 });
    expect(below.left).toBe(100);
    expect(below.top).toBe(230);
    const above = toolbarPlacement({ x: 100, y: 400, width: 200, height: 120 }, 1, { w: 800, h: 600 });
    expect(above.top).toBe(314);
  });
});
