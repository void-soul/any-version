import { describe, expect, it } from "vitest";
import {
  arrowHeadAngle,
  arrowPolyline,
  arrowShaft,
  defaultArrowControl,
  quadraticPoint,
} from "./arrowGeometry";
import {
  arrowHandlePoints,
  finishArrowPointDrag,
  hitTestArrowHandle,
  previewArrowPoint,
  setArrowStyle,
} from "./arrowModel";
import {
  annotationBounds,
  createAnnotation,
  hitTestAnnotation,
  translateAnnotation,
  undo,
  type Annotation,
  type HistoryState,
} from "./annotationModel";

function arrowAnn(extra: Partial<Annotation> = {}): Annotation {
  return createAnnotation(1, "arrow", [{ x: 0, y: 0 }, { x: 100, y: 0 }], "#ef4444", 3, extra);
}

function stateWith(annotations: Annotation[]): HistoryState {
  return { annotations, past: [], future: [] };
}

describe("arrow geometry", () => {
  it("默认曲线控制点在起终点中点并沿法线拱起", () => {
    expect(defaultArrowControl({ x: 0, y: 0 }, { x: 100, y: 0 })).toEqual({ x: 50, y: -22 });
    expect(defaultArrowControl({ x: 10, y: 10 }, { x: 10, y: 10 })).toEqual({ x: 10, y: 10 });
  });

  it("二次贝塞尔端点与中点正确，折线采样覆盖整条曲线", () => {
    const a = { x: 0, y: 0 };
    const c = { x: 50, y: -50 };
    const b = { x: 100, y: 0 };
    expect(quadraticPoint(a, c, b, 0)).toEqual(a);
    expect(quadraticPoint(a, c, b, 1)).toEqual(b);
    expect(quadraticPoint(a, c, b, 0.5)).toEqual({ x: 50, y: -25 });
    const straight = arrowPolyline(arrowAnn());
    expect(straight).toEqual([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
    ]);
    const curved = arrowPolyline(arrowAnn({ curved: true, points: [a, b, c] }), 8);
    expect(curved).toHaveLength(9);
    expect(curved[0]).toEqual(a);
    expect(curved[8]).toEqual(b);
  });

  it("箭头杆部按头部长度回退，曲线沿终点切线决定箭头方向", () => {
    const straight = arrowShaft(arrowAnn(), 10);
    expect(straight.end).toEqual({ x: 90, y: 0 });
    expect(straight.control).toBeNull();
    expect(straight.headAngle).toBeCloseTo(0, 6);
    const curved = arrowShaft(
      arrowAnn({ curved: true, points: [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 50, y: -50 }] }),
      10,
    );
    expect(curved.control).not.toBeNull();
    expect(Math.hypot(curved.end.x - 100, curved.end.y)).toBeCloseTo(10, 2);
    expect(curved.headAngle).toBeCloseTo(Math.PI / 4, 5);
    expect(arrowHeadAngle(arrowAnn())).toBeCloseTo(0, 6);
  });
});

describe("arrow styles and handles", () => {
  it("切换虚线/曲线写入历史，首次开启曲线生成控制点，重复设置不写历史", () => {
    const start = stateWith([arrowAnn()]);
    expect(setArrowStyle(start, 1, { dashed: false })).toBe(start);
    const dashed = setArrowStyle(start, 1, { dashed: true });
    expect(dashed.annotations[0].dashed).toBe(true);
    expect(dashed.annotations[0].points).toHaveLength(2);
    expect(undo(dashed).annotations[0].dashed).toBeFalsy();
    const curved = setArrowStyle(dashed, 1, { curved: true });
    expect(curved.annotations[0].curved).toBe(true);
    expect(curved.annotations[0].points).toHaveLength(3);
    expect(curved.annotations[0].points[2]).toEqual(defaultArrowControl({ x: 0, y: 0 }, { x: 100, y: 0 }));
    expect(setArrowStyle(curved, 1, { curved: true })).toBe(curved);
    const plain = setArrowStyle(curved, 1, { curved: false });
    expect(plain.annotations[0].curved).toBe(false);
    expect(plain.annotations[0].points).toHaveLength(3);
  });

  it("曲线箭头有起点/终点/控制点三个手柄，直线箭头只有两个", () => {
    const straight = arrowAnn();
    expect(arrowHandlePoints(straight).map((h) => h.index)).toEqual([0, 1]);
    expect(hitTestArrowHandle(straight, { x: 98, y: 2 }, 8)).toBe(1);
    expect(hitTestArrowHandle(straight, { x: 50, y: 0 }, 8)).toBeNull();
    const curved = setArrowStyle(stateWith([straight]), 1, { curved: true }).annotations[0];
    const handles = arrowHandlePoints(curved);
    expect(handles.map((h) => h.index)).toEqual([0, 1, 2]);
    expect(handles[2].control).toBe(true);
    const control = curved.points[2];
    expect(hitTestArrowHandle(curved, { x: control.x + 2, y: control.y - 2 }, 8)).toBe(2);
  });

  it("拖拽箭头端点/控制点：预览不写历史，结束时写一次历史并可撤销", () => {
    const curved = setArrowStyle(stateWith([arrowAnn()]), 1, { curved: true });
    const preview = previewArrowPoint(curved, 1, 2, { x: 60, y: 80 });
    expect(preview.annotations[0].points[2]).toEqual({ x: 60, y: 80 });
    expect(preview.past).toEqual(curved.past);
    const snapshot = curved.annotations;
    const done = finishArrowPointDrag(preview, 1, 1, { x: 200, y: 50 }, snapshot);
    expect(done.annotations[0].points[1]).toEqual({ x: 200, y: 50 });
    expect(done.past[done.past.length - 1]).toBe(snapshot);
    expect(undo(done).annotations).toEqual(snapshot);
    expect(finishArrowPointDrag(curved, 1, 0, { x: 0, y: 0 }, snapshot).annotations[0].points[0]).toEqual({
      x: 0,
      y: 0,
    });
    const other = stateWith([createAnnotation(2, "rect", [{ x: 0, y: 0 }, { x: 10, y: 10 }], "#fff", 2)]);
    expect(finishArrowPointDrag(other, 2, 0, { x: 5, y: 5 }, other.annotations)).toBe(other);
  });

  it("曲线箭头的命中与边界跟随曲线，整体平移带动控制点", () => {
    const curved = setArrowStyle(stateWith([arrowAnn()]), 1, { curved: true }).annotations[0];
    expect(hitTestAnnotation(curved, { x: 50, y: -11 }, 1)).toBe(true);
    expect(hitTestAnnotation(curved, { x: 50, y: -22 }, 1)).toBe(false);
    const bounds = annotationBounds(curved);
    expect(bounds.y).toBeCloseTo(-11, 5);
    expect(bounds.height).toBeCloseTo(11, 5);
    const moved = translateAnnotation(curved, 10, 20);
    expect(moved.points[0]).toEqual({ x: 10, y: 20 });
    expect(moved.points[2]).toEqual({ x: 60, y: -2 });
  });
});
