import { describe, expect, it } from "vitest";
import { groupChildCategories, selectAggregateItems } from "../catalogView";
import type { Classification, ClassificationData, Item, ItemData } from "../types";

const item = (id: number, name: string, data: ItemData = {}): Item => ({
  id, classificationId: 1, name, itemType: 0, data, shortcutKey: null, globalShortcutKey: false, order: id,
});
const category = (id: number, parentId: number | null, data: ClassificationData = {}): Classification => ({
  id, parentId, name: `分类${id}`, classificationType: 2, data, shortcutKey: null, globalShortcutKey: false, order: id,
});

describe("selectAggregateItems", () => {
  const items = [item(1, "B", { openNumber: 1, lastOpen: 9 }), item(2, "A"), item(3, "C", { openNumber: 5, lastOpen: 2 })];
  const names = (data?: ClassificationData) =>
    selectAggregateItems(items, data && category(1, null, data)).map((entry) => entry.name);

  it("默认按次数，可按最近启动或名称，并遵守数量上限", () => {
    expect(names()).toEqual(["C", "B"]);
    expect(names({ aggregateSort: "lastOpen" })).toEqual(["B", "C"]);
    expect(names({ aggregateSort: "name" })).toEqual(["A", "B", "C"]);
    expect(names({ aggregateItemCount: 1 })).toEqual(["C"]);
  });
});

describe("groupChildCategories", () => {
  it("按父分类归组并保持顺序，顶级分类不入组", () => {
    const map = groupChildCategories([category(1, null), category(3, 1), category(2, 1), category(4, 3)]);
    expect(map.get(1)?.map((entry) => entry.id)).toEqual([3, 2]);
    expect(map.get(3)?.map((entry) => entry.id)).toEqual([4]);
    expect(map.size).toBe(2);
  });
});
