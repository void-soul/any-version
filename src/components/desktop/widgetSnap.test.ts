import { describe, expect, it } from "vitest";
import { snapWidgetMove } from "./widgetSnap";

const bounds = { x: 0, y: 0, width: 1920, height: 1040 };

describe("snapWidgetMove", () => {
  it("自身边缘靠近其它组件边缘时吸附对齐", () => {
    const other = { x: 300, y: 100, width: 200, height: 120 };
    const rect = { x: 196, y: 300, width: 100, height: 80 };
    // 自身右边缘 296 距 other 左边缘 300 为 4 → 向右吸到 300（x=200）
    expect(snapWidgetMove(rect, [other], bounds, 8)).toEqual({ x: 200, y: 300 });
  });

  it("中线与中线靠近时吸附", () => {
    const other = { x: 155, y: 400, width: 100, height: 80 }; // 中线 x=205
    const rect = { x: 100, y: 100, width: 200, height: 80 }; // 中线 x=200
    expect(snapWidgetMove(rect, [other], null, 8)).toEqual({ x: 105, y: 100 });
  });

  it("靠近屏幕工作区边缘与中线时吸附", () => {
    expect(snapWidgetMove({ x: 5, y: 3, width: 300, height: 200 }, [], bounds, 8)).toEqual({
      x: 0,
      y: 0,
    });
    // 工作区水平中线 960，自身宽 200（中线 x+100）：864 → 860
    expect(snapWidgetMove({ x: 864, y: 500, width: 200, height: 100 }, [], bounds, 8)).toEqual({
      x: 860,
      y: 500,
    });
  });

  it("超出阈值不吸附，多个候选取最近", () => {
    const other = { x: 500, y: 100, width: 100, height: 100 };
    // 自身右边缘 485 距 500 为 15 > 8
    expect(snapWidgetMove({ x: 385, y: 300, width: 100, height: 80 }, [other], null, 8)).toEqual({
      x: 385,
      y: 300,
    });
    // 左边缘距 a 右边缘 100 为 6；右边缘距 b 左边缘 196 为 2 → 取最近的 2
    const candidates = [
      { x: 0, y: 0, width: 100, height: 100 },
      { x: 196, y: 0, width: 50, height: 100 },
    ];
    expect(
      snapWidgetMove({ x: 94, y: 500, width: 100, height: 100 }, candidates, null, 8),
    ).toEqual({ x: 96, y: 500 });
    // 左边缘 90 距 100 为 10 > 8；右边缘 190 距 196 为 6 → 只吸这一处
    expect(
      snapWidgetMove({ x: 90, y: 500, width: 100, height: 100 }, candidates, null, 8),
    ).toEqual({ x: 96, y: 500 });
  });
});
