import { describe, expect, it } from "vitest";
import {
  clampCornerRadius,
  convertSelectionKind,
  ellipseSelection,
  handlePoint,
  handleResizeBounds,
  hitSelectionHandle,
  moveSelection,
  polygonSelection,
  rectSelection,
  roundSelectionShape,
  scaleSelectionToBounds,
  selectionBounds,
  selectionSignature,
  setSelectionCornerRadius,
  shapeContains,
} from "./selectionShape";

describe("selection shapes", () => {
  it("矩形与椭圆按类型判定包含关系", () => {
    const rect = rectSelection({ x: 10, y: 20, width: 100, height: 50 });
    expect(selectionBounds(rect)).toEqual({ x: 10, y: 20, width: 100, height: 50 });
    expect(shapeContains(rect, { x: 10, y: 20 })).toBe(true);
    expect(shapeContains(rect, { x: 110, y: 70 })).toBe(true);
    expect(shapeContains(rect, { x: 111, y: 70 })).toBe(false);

    const ellipse = ellipseSelection({ x: 0, y: 0, width: 100, height: 50 });
    expect(shapeContains(ellipse, { x: 50, y: 25 })).toBe(true);
    expect(shapeContains(ellipse, { x: 2, y: 2 })).toBe(false);
  });

  it("多边形按射线法判定包含并计算外接矩形", () => {
    const poly = polygonSelection([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 50, y: 80 },
    ]);
    expect(selectionBounds(poly)).toEqual({ x: 0, y: 0, width: 100, height: 80 });
    expect(shapeContains(poly, { x: 50, y: 20 })).toBe(true);
    expect(shapeContains(poly, { x: 5, y: 70 })).toBe(false);
  });

  it("命中控制点取容差内最近的一个，超出容差返回 null", () => {
    const rect = rectSelection({ x: 100, y: 100, width: 200, height: 100 });
    expect(handlePoint(selectionBounds(rect), "se")).toEqual({ x: 300, y: 200 });
    expect(hitSelectionHandle(rect, { x: 302, y: 198 }, 8)).toBe("se");
    expect(hitSelectionHandle(rect, { x: 200, y: 100 }, 8)).toBe("n");
    expect(hitSelectionHandle(rect, { x: 200, y: 150 }, 8)).toBeNull();
  });

  it("拖动边缘控制点缩放并夹取在显示器与最小尺寸内", () => {
    const bounds = { x: 50, y: 50, width: 100, height: 80 };
    expect(handleResizeBounds(bounds, "e", 20, 0, { minSize: 4, maxWidth: 300, maxHeight: 300 })).toEqual({
      x: 50,
      y: 50,
      width: 120,
      height: 80,
    });
    expect(handleResizeBounds(bounds, "w", 100, 0, { minSize: 4, maxWidth: 300, maxHeight: 300 })).toEqual({
      x: 146,
      y: 50,
      width: 4,
      height: 80,
    });
    expect(handleResizeBounds(bounds, "s", 0, 500, { minSize: 4, maxWidth: 300, maxHeight: 300 })).toEqual({
      x: 50,
      y: 50,
      width: 100,
      height: 250,
    });
    expect(handleResizeBounds(bounds, "n", 0, -100, { minSize: 4, maxWidth: 300, maxHeight: 300 })).toEqual({
      x: 50,
      y: 0,
      width: 100,
      height: 130,
    });
  });

  it("角点拖动按住 Shift 时保持原始宽高比", () => {
    const bounds = { x: 0, y: 0, width: 100, height: 50 };
    const resized = handleResizeBounds(bounds, "se", 50, 0, {
      minSize: 4,
      maxWidth: 1000,
      maxHeight: 1000,
      keepAspect: true,
    });
    expect(resized.width).toBe(150);
    expect(resized.height).toBe(75);
    const fromHeight = handleResizeBounds(bounds, "se", 0, 50, {
      minSize: 4,
      maxWidth: 1000,
      maxHeight: 1000,
      keepAspect: true,
    });
    expect(fromHeight.width).toBe(200);
    expect(fromHeight.height).toBe(100);
  });

  it("平移选区夹取在显示器范围内，多边形整体平移点位", () => {
    const rect = rectSelection({ x: 10, y: 10, width: 50, height: 50 });
    expect(selectionBounds(moveSelection(rect, -100, 20, { width: 200, height: 200 }))).toEqual({
      x: 0,
      y: 30,
      width: 50,
      height: 50,
    });
    const poly = polygonSelection([
      { x: 10, y: 10 },
      { x: 40, y: 10 },
      { x: 25, y: 40 },
    ]);
    const moved = moveSelection(poly, 5, 5, { width: 200, height: 200 });
    expect(selectionBounds(moved)).toEqual({ x: 15, y: 15, width: 30, height: 30 });
  });

  it("缩放到新外接矩形时多边形点位按比例缩放，圆角夹取到短边一半", () => {
    const poly = polygonSelection(
      [
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 10, y: 10 },
      ],
      "polygon",
      8,
    );
    const scaled = scaleSelectionToBounds(poly, { x: 20, y: 30, width: 40, height: 6 });
    expect(selectionBounds(scaled)).toEqual({ x: 20, y: 30, width: 40, height: 6 });
    if (scaled.kind === "polygon") {
      expect(scaled.points[2]).toEqual({ x: 60, y: 36 });
      expect(scaled.cornerRadius).toBe(3);
    }
    expect(setSelectionCornerRadius(poly, 100).kind).toBe("polygon");
    expect(ellipseSelection({ x: 0, y: 0, width: 20, height: 20 }).kind).toBe("ellipse");
    expect(clampCornerRadius({ x: 0, y: 0, width: 20, height: 10 }, 99)).toBe(5);
    expect(clampCornerRadius({ x: 0, y: 0, width: 20, height: 10 }, -1)).toBe(0);
  });

  it("切换形状保持外接矩形与圆角（矩形→多边形取四角，椭圆→多边形采样）", () => {
    const rect = rectSelection({ x: 10, y: 20, width: 100, height: 60 }, 12);
    const poly = convertSelectionKind(rect, "polygon");
    expect(selectionBounds(poly)).toEqual({ x: 10, y: 20, width: 100, height: 60 });
    if (poly.kind === "polygon") {
      expect(poly.points).toHaveLength(4);
      expect(poly.cornerRadius).toBe(12);
    }
    const ellipse = convertSelectionKind(rect, "ellipse");
    expect(ellipse).toEqual({ kind: "ellipse", rect: { x: 10, y: 20, width: 100, height: 60 } });
    const fromEllipse = convertSelectionKind(ellipse, "free");
    if (fromEllipse.kind === "free") {
      expect(fromEllipse.points.length).toBe(24);
      expect(fromEllipse.cornerRadius).toBe(0);
    }
    const back = convertSelectionKind(poly, "rect");
    expect(back.kind).toBe("rect");
    if (back.kind === "rect") expect(back.rect).toEqual({ x: 10, y: 20, width: 100, height: 60 });
  });

  it("确认前取整坐标并重新夹取圆角", () => {
    const shape = rectSelection({ x: 10.4, y: 20.6, width: 99.6, height: 30.2 }, 40);
    const rounded = roundSelectionShape(shape);
    expect(rounded.kind).toBe("rect");
    if (rounded.kind === "rect") {
      expect(rounded.rect).toEqual({ x: 10, y: 21, width: 100, height: 30 });
      expect(rounded.cornerRadius).toBe(15);
    }
    const poly = roundSelectionShape(
      polygonSelection(
        [
          { x: 1.4, y: 2.6 },
          { x: 20.5, y: 2.2 },
          { x: 10.2, y: 21.8 },
        ],
        "polygon",
        15,
      ),
    );
    expect(poly.kind).toBe("polygon");
    if (poly.kind === "polygon") {
      expect(poly.points[0]).toEqual({ x: 1, y: 3 });
      expect(poly.cornerRadius).toBe(10);
    }
  });

  it("选区签名随几何变化，与圆角无关", () => {
    const a = rectSelection({ x: 0, y: 0, width: 10, height: 10 }, 0);
    const b = rectSelection({ x: 0, y: 0, width: 10, height: 10 }, 5);
    const c = rectSelection({ x: 1, y: 0, width: 10, height: 10 }, 0);
    expect(selectionSignature(a)).toBe(selectionSignature(b));
    expect(selectionSignature(a)).not.toBe(selectionSignature(c));
  });
});
