import { describe, expect, it } from "vitest";
import {
  barsPlacement,
  clampBarPosition,
  clampRect,
  intersectRect,
  localWindowRects,
  normalizeRect,
  pickWindowAt,
  rectFromPoints,
  rectToCss,
  type BarSize,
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

  it("rectToCss 把物理像素选区换算为 CSS 像素，非法缩放回退为 1", () => {
    expect(rectToCss({ x: 200, y: 100, width: 400, height: 300 }, 2)).toEqual({
      x: 100,
      y: 50,
      width: 200,
      height: 150,
    });
    expect(rectToCss({ x: 200, y: 100, width: 400, height: 300 }, 0)).toEqual({
      x: 200,
      y: 100,
      width: 400,
      height: 300,
    });
  });

  it("barsPlacement 在左下角小选区一上一下贴靠、左对齐且互不重叠", () => {
    // 模拟用户截图场景：靠左、靠近底部、扁窄小选区，工具栏比选区宽很多
    const topBar: BarSize = { width: 540, height: 44 };
    const bottomBar: BarSize = { width: 560, height: 40 };
    const selection = { x: 180, y: 520, width: 240, height: 70 };
    const viewport = { w: 1280, h: 800 };
    const result = barsPlacement(topBar, bottomBar, selection, viewport);

    expect(result.top).not.toBeNull();
    const top = result.top!;
    // 左对齐选区左边缘，而不是居中导致向左甩出一大截
    expect(top.left).toBe(selection.x);
    expect(result.bottom.left).toBe(selection.x);
    // 属性条在选区上方，标注栏在选区下方
    expect(top.top + topBar.height).toBeLessThan(selection.y);
    expect(result.bottom.top).toBeGreaterThanOrEqual(selection.y + selection.height);
  });

  it("barsPlacement 靠近屏幕顶边时两条按顺序整体放到选区下方且互不重叠", () => {
    const topBar: BarSize = { width: 560, height: 44 };
    const bottomBar: BarSize = { width: 560, height: 40 };
    const selection = { x: 60, y: 10, width: 300, height: 120 };
    const result = barsPlacement(topBar, bottomBar, selection, { w: 1280, h: 800 });

    expect(result.top).toEqual({ left: 60, top: 138 });
    expect(result.bottom).toEqual({ left: 60, top: 138 + 44 + 8 });
    expect(result.bottom.top).toBeGreaterThanOrEqual(result.top!.top + topBar.height);
  });

  it("barsPlacement 上下空间都不够时兜底叠放在视口底部且互不重叠、不出屏", () => {
    const topBar: BarSize = { width: 560, height: 44 };
    const bottomBar: BarSize = { width: 560, height: 40 };
    // 上方 40px、下方 20px 都不够两条堆叠 → 触发底部兜底叠放
    const selection = { x: 100, y: 40, width: 300, height: 740 };
    const result = barsPlacement(topBar, bottomBar, selection, { w: 1280, h: 800 });
    expect(result.top).not.toBeNull();
    const top = result.top!;
    expect(top.top).toBe(800 - 44 - 8 - 40 - 12);
    expect(result.bottom.top).toBe(top.top + topBar.height + 8);
    expect(result.bottom.top + bottomBar.height).toBeLessThanOrEqual(800 - 12);
  });

  it("barsPlacement 两条放在选区上方时互不重叠且避开选区", () => {
    const topBar: BarSize = { width: 560, height: 44 };
    const bottomBar: BarSize = { width: 560, height: 40 };
    // 选区上方有 150px（够两条堆叠 44+8+40+8=100），下方只有 16px 放不下标注栏 → 两条都放上方
    const selection = { x: 100, y: 150, width: 300, height: 640 };
    const result = barsPlacement(topBar, bottomBar, selection, { w: 1280, h: 806 });
    expect(result.top).not.toBeNull();
    const top = result.top!;
    expect(top.top).toBe(150 - 44 - 40 - 16);
    expect(result.bottom.top).toBe(150 - 40 - 8);
    expect(result.bottom.top + bottomBar.height).toBeLessThanOrEqual(selection.y);
  });

  it("barsPlacement 在右侧贴边或超窄视口时水平夹取不出屏", () => {
    const topBar: BarSize = { width: 540, height: 44 };
    const bottomBar: BarSize = { width: 560, height: 40 };
    const viewport = { w: 900, h: 700 };
    const result = barsPlacement(
      topBar,
      bottomBar,
      { x: 830, y: 250, width: 60, height: 80 },
      viewport,
    );
    expect(result.top!.left).toBe(900 - 540 - 12);
    expect(result.bottom.left).toBe(900 - 560 - 12);

    // 条宽超过视口宽度时贴边距 12
    const narrow = barsPlacement(
      { width: 700, height: 44 },
      { width: 700, height: 40 },
      { x: 10, y: 200, width: 50, height: 50 },
      { w: 500, h: 700 },
    );
    expect(narrow.top!.left).toBe(12);
    expect(narrow.bottom.left).toBe(12);
  });

  it("clampBarPosition 将手动拖动后的工具栏保持在视口内", () => {
    const bar: BarSize = { width: 400, height: 44 };
    const viewport = { w: 1000, h: 700 };
    expect(clampBarPosition({ left: 200, top: 300 }, bar, viewport)).toEqual({ left: 200, top: 300 });
    expect(clampBarPosition({ left: -50, top: -20 }, bar, viewport)).toEqual({ left: 12, top: 12 });
    expect(clampBarPosition({ left: 9999, top: 9999 }, bar, viewport)).toEqual({ left: 588, top: 644 });
    // 视口比工具栏还窄时贴左边距，不出现负值。
    expect(clampBarPosition({ left: 100, top: 100 }, { width: 800, height: 44 }, { w: 600, h: 700 })).toEqual({
      left: 12,
      top: 100,
    });
  });

  it("barsPlacement 无上方属性条（录屏态）时标注栏下方优先、不足翻上方", () => {
    const bottomBar: BarSize = { width: 400, height: 60 };
    const viewport = { w: 800, h: 600 };
    expect(barsPlacement(null, bottomBar, { x: 250, y: 120, width: 200, height: 100 }, viewport)).toEqual({
      top: null,
      bottom: { left: 250, top: 228 },
    });
    expect(barsPlacement(null, bottomBar, { x: 250, y: 520, width: 200, height: 60 }, viewport)).toEqual({
      top: null,
      bottom: { left: 250, top: 452 },
    });
  });
});
