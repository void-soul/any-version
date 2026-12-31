import { describe, expect, it } from "vitest";
import { boundaryBox, commonParentOf, stripNodeIds, summaryBracket, type NodeRect } from "../overlayGeometry";
import type { MindmapNode } from "../types";

function node(id: string, parentId: string | null): MindmapNode {
  return {
    id, documentId: "doc", parentId, name: id, detail: "", kind: "other",
    color: "#fff", positionX: 0, positionY: 0,
  };
}

function rect(x: number, y: number, width = 200, height = 90): NodeRect {
  return { x, y, width, height };
}

describe("commonParentOf", () => {
  const byId = new Map<string, MindmapNode>([
    ["r", node("r", null)],
    ["a", node("a", "r")],
    ["b", node("b", "r")],
    ["c", node("c", "a")],
  ]);

  it("同级同父级节点可以建概要", () => {
    expect(commonParentOf(["a", "b"], byId)).toEqual({ ok: true, parentId: "r" });
  });

  it("多个根节点（parentId 均为 null）也视为同一层级", () => {
    const roots = new Map<string, MindmapNode>([["x", node("x", null)], ["y", node("y", null)]]);
    expect(commonParentOf(["x", "y"], roots)).toEqual({ ok: true, parentId: null });
  });

  it("跨父级节点不能建概要", () => {
    expect(commonParentOf(["a", "c"], byId).ok).toBe(false);
    expect(commonParentOf(["a", "b", "c"], byId).ok).toBe(false);
  });

  it("空列表或未知节点回退为不可用", () => {
    expect(commonParentOf([], byId).ok).toBe(false);
    expect(commonParentOf(["a", "ghost"], byId).ok).toBe(false);
  });
});

describe("boundaryBox", () => {
  const rects = new Map<string, NodeRect>([
    ["a", rect(0, 0)],
    ["b", rect(0, 120)],
    ["c", rect(400, 500)],
  ]);

  it("只包围所选节点（不含未选中的子节点），并留出固定 padding", () => {
    const box = boundaryBox(["a", "b"], rects);
    expect(box).toEqual({ x: -18, y: -18, width: 236, height: 246 });
  });

  it("未知节点被忽略；没有可见节点时返回 null", () => {
    expect(boundaryBox(["a", "ghost"], rects)).toEqual({ x: -18, y: -18, width: 236, height: 126 });
    expect(boundaryBox(["ghost"], rects)).toBeNull();
  });
});

describe("summaryBracket", () => {
  const rects = new Map<string, NodeRect>([
    ["a", rect(0, 0)],
    ["b", rect(0, 120)],
  ]);

  it("lr 方向括线画在节点右侧，标签贴在括线外侧", () => {
    const br = summaryBracket(["a", "b"], rects, "lr")!;
    expect(br.d.startsWith("M 206 8 H 216 Q 226 8 226 18 V 192")).toBe(true);
    expect(br.labelX).toBe(236);
    expect(br.labelY).toBe(105);
    expect(br.labelTransform).toBe("translate(0,-50%)");
  });

  it("rl 方向括线镜像到左侧", () => {
    const br = summaryBracket(["a", "b"], rects, "rl")!;
    expect(br.d.startsWith("M -6 8 H -16 Q -26 8 -26 18 V 192")).toBe(true);
    expect(br.labelX).toBe(-36);
    expect(br.labelTransform).toBe("translate(-100%,-50%)");
  });

  it("tb / bt 方向改为横向括线，标签在下方 / 上方", () => {
    const wide = new Map<string, NodeRect>([["a", rect(0, 0)], ["b", rect(220, 0)]]);
    const tb = summaryBracket(["a", "b"], wide, "tb")!;
    expect(tb.d.startsWith("M 8 96 V 106 Q 8 116 18 116 H 402")).toBe(true);
    expect(tb.labelY).toBe(128);
    expect(tb.labelTransform).toBe("translate(-50%,0)");
    const bt = summaryBracket(["a", "b"], wide, "bt")!;
    expect(bt.d.startsWith("M 8 -6 V -16 Q 8 -26 18 -26 H 402")).toBe(true);
    expect(bt.labelTransform).toBe("translate(-50%,-100%)");
  });

  it("单个矮节点退化为短横线，不画畸形括线", () => {
    const single = new Map<string, NodeRect>([["a", rect(0, 0, 200, 30)]]);
    const br = summaryBracket(["a"], single, "lr")!;
    expect(br.d).toBe("M 206 15 H 226");
  });

  it("没有可见节点时返回 null", () => {
    expect(summaryBracket(["ghost"], rects, "lr")).toBeNull();
  });
});

describe("stripNodeIds", () => {
  it("剔除已删除节点，空标注整条丢弃，未涉及的标注保持原引用", () => {
    const items = [
      { id: "s1", nodeIds: ["a", "b"] },
      { id: "s2", nodeIds: ["c", "d"] },
      { id: "s3", nodeIds: ["a"] },
    ];
    const removed = new Set(["a", "c"]);
    const out = stripNodeIds(items, removed);
    expect(out.map((x) => x.id)).toEqual(["s1", "s2"]);
    expect(out[0].nodeIds).toEqual(["b"]);
    expect(out[1].nodeIds).toEqual(["d"]);
  });

  it("没有任何节点被删时原样返回（可做引用比较）", () => {
    const items = [{ id: "s1", nodeIds: ["a"] }];
    const out = stripNodeIds(items, new Set(["zzz"]));
    expect(out).toHaveLength(1);
    expect(out[0]).toBe(items[0]);
  });
});
