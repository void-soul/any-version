import { describe, expect, it } from "vitest";
import {
  annotationBounds,
  commit,
  createAnnotation,
  editNumber,
  editText,
  emptyHistory,
  hitTestAnnotation,
  hitTestTopmost,
  nextNumber,
  numberArrowTarget,
  numberRadius,
  recolorAnnotation,
  redo,
  removeAnnotation,
  renumberAll,
  stepNumber,
  translateAnnotation,
  undo,
  type Annotation,
  type HistoryState,
} from "./annotationModel";

function numberAnn(id: number, x: number, y: number, value: number): Annotation {
  return createAnnotation(id, "number", [{ x, y }], "#ef4444", 3, { number: value });
}

function stateWith(annotations: Annotation[]): HistoryState {
  return { annotations, past: [], future: [] };
}

describe("annotation numbering", () => {
  it("新编号默认取当前最大编号 + 1，没有编号时从 1 开始", () => {
    const list = [
      createAnnotation(1, "rect", [{ x: 0, y: 0 }, { x: 10, y: 10 }], "#fff", 2),
      numberAnn(2, 20, 20, 1),
      numberAnn(3, 40, 40, 4),
    ];
    expect(nextNumber([])).toBe(1);
    expect(nextNumber(list)).toBe(5);
  });

  it("编辑某个编号只改这一项，不重排其它编号，并可撤销/重做", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1), numberAnn(2, 30, 30, 2), numberAnn(3, 50, 50, 3)]);
    const edited = editNumber(start, 2, "8");
    expect(edited.annotations.map((a) => a.number)).toEqual([1, 8, 3]);
    const undone = undo(edited);
    expect(undone.annotations.map((a) => a.number)).toEqual([1, 2, 3]);
    const redone = redo(undone);
    expect(redone.annotations.map((a) => a.number)).toEqual([1, 8, 3]);
  });

  it("非法编号不产生历史记录", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1)]);
    expect(editNumber(start, 1, "abc")).toBe(start);
    expect(editNumber(start, 1, "-2")).toBe(start);
    expect(editNumber(start, 1, 1)).toBe(start);
  });

  it("允许把编号改成 0 或重复值", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1), numberAnn(2, 30, 30, 2)]);
    expect(editNumber(start, 1, 0).annotations[0].number).toBe(0);
    expect(editNumber(start, 1, 2).annotations.map((a) => a.number)).toEqual([2, 2]);
  });

  it("重排编号按创建顺序依次改为 1..n", () => {
    const start = stateWith([
      numberAnn(1, 10, 10, 5),
      createAnnotation(2, "rect", [{ x: 0, y: 0 }, { x: 5, y: 5 }], "#fff", 1),
      numberAnn(3, 30, 30, 9),
      numberAnn(4, 50, 50, 2),
    ]);
    const renumbered = renumberAll(start);
    const numbers = renumbered.annotations.filter((a) => a.kind === "number").map((a) => a.number);
    expect(numbers).toEqual([1, 2, 3]);
    expect(undo(renumbered).annotations.filter((a) => a.kind === "number").map((a) => a.number)).toEqual([5, 9, 2]);
  });

  it("已经有序时重排不产生历史", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1), numberAnn(2, 30, 30, 2)]);
    expect(renumberAll(start)).toBe(start);
  });

  it("步进按钮增减编号，最低为 1，并可撤销", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1), numberAnn(2, 30, 30, 5)]);
    const inc = stepNumber(start, 2, 1);
    expect(inc.annotations[1].number).toBe(6);
    expect(stepNumber(start, 1, -1)).toBe(start);
    const dec = stepNumber(inc, 2, -1);
    expect(dec.annotations[1].number).toBe(5);
    expect(undo(inc).annotations[1].number).toBe(5);
  });

  it("编号创建时带出的箭头随编号整体移动，无箭头的编号二点指向为空", () => {
    expect(numberArrowTarget(numberAnn(1, 100, 100, 1))).toBeNull();
    const withArrow = createAnnotation(
      2,
      "number",
      [{ x: 100, y: 100 }, { x: 160, y: 140 }],
      "#ef4444",
      3,
      { number: 2 },
    );
    expect(numberArrowTarget(withArrow)).toEqual({ x: 160, y: 140 });
    const shifted = translateAnnotation(withArrow, 5, -3);
    expect(shifted.points).toEqual([{ x: 105, y: 97 }, { x: 165, y: 137 }]);
    expect(numberArrowTarget(shifted)).toEqual({ x: 165, y: 137 });
  });

  it("编号箭头参与边界与命中判定", () => {
    const badge = createAnnotation(
      1,
      "number",
      [{ x: 100, y: 100 }, { x: 220, y: 100 }],
      "#ef4444",
      3,
      { number: 1 },
    );
    const r = numberRadius(badge);
    expect(annotationBounds(badge)).toEqual({ x: 100 - r, y: 100 - r, width: 120 + r, height: r * 2 });
    expect(hitTestAnnotation(badge, { x: 160, y: 101 }, 1)).toBe(true);
    expect(hitTestAnnotation(badge, { x: 160, y: 140 }, 1)).toBe(false);
  });

  it("编辑文字：空内容删除标注，内容不变不写历史", () => {
    const text = createAnnotation(1, "text", [{ x: 10, y: 10 }], "#fff", 2, { text: "旧" });
    const start = stateWith([text]);
    expect(editText(start, 1, "旧")).toBe(start);
    const edited = editText(start, 1, "新");
    expect(edited.annotations[0].text).toBe("新");
    expect(editText(edited, 1, "").annotations).toEqual([]);
  });

  it("修改标注颜色：只改目标标注，颜色不变不写历史", () => {
    const rect = createAnnotation(1, "rect", [{ x: 0, y: 0 }, { x: 10, y: 10 }], "#ef4444", 2);
    const line = createAnnotation(2, "line", [{ x: 0, y: 0 }, { x: 10, y: 0 }], "#ef4444", 2);
    const start = stateWith([rect, line]);
    expect(recolorAnnotation(start, 1, "#ef4444")).toBe(start);
    const recolored = recolorAnnotation(start, 1, "#22c55e");
    expect(recolored.annotations[0].color).toBe("#22c55e");
    expect(recolored.annotations[1].color).toBe("#ef4444");
    expect(undo(recolored).annotations[0].color).toBe("#ef4444");
  });
});

describe("history", () => {
  it("commit 后的撤销重做保持标注顺序", () => {
    const a = createAnnotation(1, "line", [{ x: 0, y: 0 }, { x: 5, y: 5 }], "#fff", 2);
    const b = createAnnotation(2, "pen", [{ x: 1, y: 1 }, { x: 2, y: 2 }], "#fff", 2);
    const s1 = commit(emptyHistory(), [a]);
    const s2 = commit(s1, [a, b]);
    expect(undo(s2).annotations).toEqual([a]);
    expect(redo(undo(s2)).annotations).toEqual([a, b]);
  });

  it("删除选中的编号后撤销可恢复", () => {
    const start = stateWith([numberAnn(1, 10, 10, 1), numberAnn(2, 30, 30, 2)]);
    const removed = removeAnnotation(start, 1);
    expect(removed.annotations.map((a) => a.id)).toEqual([2]);
    expect(undo(removed).annotations.map((a) => a.id)).toEqual([1, 2]);
  });
});

describe("hit testing", () => {
  it("编号命中范围为圆标半径加容差，文本命中范围为估算边框", () => {
    const badge = numberAnn(1, 100, 100, 1);
    const r = numberRadius(badge);
    expect(hitTestAnnotation(badge, { x: 100 + r - 1, y: 100 }, 2)).toBe(true);
    expect(hitTestAnnotation(badge, { x: 100 + r + 10, y: 100 }, 2)).toBe(false);
    const text = createAnnotation(2, "text", [{ x: 50, y: 60 }], "#fff", 2, { text: "中文AB", fontSize: 20 });
    const bounds = annotationBounds(text);
    expect(bounds.width).toBeCloseTo((2 + 1.16) * 20, 4);
    expect(hitTestAnnotation(text, { x: 55, y: 65 }, 0)).toBe(true);
    expect(hitTestAnnotation(text, { x: 55, y: 100 }, 0)).toBe(false);
  });

  it("矩形/椭圆/马赛克命中内部或边缘，线段按到线段距离判定", () => {
    const rect = createAnnotation(1, "rect", [{ x: 10, y: 10 }, { x: 110, y: 60 }], "#fff", 2);
    expect(hitTestAnnotation(rect, { x: 50, y: 30 }, 0)).toBe(true);
    expect(hitTestAnnotation(rect, { x: 130, y: 30 }, 0)).toBe(false);
    const ellipse = createAnnotation(2, "ellipse", [{ x: 0, y: 0 }, { x: 100, y: 50 }], "#fff", 2);
    expect(hitTestAnnotation(ellipse, { x: 50, y: 25 }, 0)).toBe(true);
    expect(hitTestAnnotation(ellipse, { x: 2, y: 2 }, 0)).toBe(false);
    const mosaic = createAnnotation(3, "mosaic", [{ x: 10, y: 10 }, { x: 30, y: 30 }], "#fff", 2);
    expect(hitTestAnnotation(mosaic, { x: 20, y: 20 }, 0)).toBe(true);
    const line = createAnnotation(4, "line", [{ x: 0, y: 0 }, { x: 100, y: 0 }], "#fff", 4);
    expect(hitTestAnnotation(line, { x: 50, y: 2 }, 0)).toBe(true);
    expect(hitTestAnnotation(line, { x: 50, y: 20 }, 0)).toBe(false);
  });

  it("重叠时优先命中后创建的标注（数组末尾）", () => {
    const first = numberAnn(1, 100, 100, 1);
    const second = numberAnn(2, 100, 100, 2);
    expect(hitTestTopmost([first, second], { x: 100, y: 100 }, 2)?.id).toBe(2);
    expect(hitTestTopmost([first, second], { x: 900, y: 900 }, 2)).toBeNull();
  });
});
