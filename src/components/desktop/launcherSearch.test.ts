import { describe, expect, it } from "vitest";
import {
  GROUP_PREVIEW_LIMIT,
  UNCATEGORIZED_KEY,
  buildClassificationMap,
  buildFileSearchOptions,
  classificationChain,
  classificationPath,
  filterItemsByQuery,
  groupItemsByCategory,
  isExcludedFromSearch,
  itemSubPath,
  matchesItemQuery,
  readCollapsedGroups,
  rootClassificationId,
  sortLauncherItems,
  toggleCollapsedGroup,
  visibleGroupItems,
} from "./launcherSearch";
import type { Classification, Item } from "../launcher/types";

function classification(partial: Partial<Classification> & { id: number }): Classification {
  return {
    parentId: null,
    name: `分类${partial.id}`,
    classificationType: 0,
    data: {},
    shortcutKey: null,
    globalShortcutKey: false,
    order: 0,
    ...partial,
  };
}

function item(partial: Partial<Item> & { id: number; name: string }): Item {
  return {
    classificationId: 1,
    itemType: 0,
    data: {},
    shortcutKey: null,
    globalShortcutKey: false,
    order: 0,
    ...partial,
  };
}

const TREE: Classification[] = [
  classification({
    id: 1,
    name: "常用",
    order: 1,
    childList: [
      classification({
        id: 2,
        parentId: 1,
        name: "浏览器",
        order: 1,
        childList: [classification({ id: 4, parentId: 2, name: "Edge", order: 1 })],
      }),
      classification({
        id: 3,
        parentId: 1,
        name: "隐藏区",
        order: 2,
        data: { excludeSearch: true },
      }),
    ],
  }),
  classification({ id: 5, name: "工具", order: 2 }),
];

describe("desktop launcher search", () => {
  it("摊平分类树并能回溯到顶级类目", () => {
    const map = buildClassificationMap(TREE);
    expect([...map.keys()].sort()).toEqual([1, 2, 3, 4, 5]);
    expect(rootClassificationId(4, map)).toBe(1);
    expect(rootClassificationId(5, map)).toBe(5);
    expect(rootClassificationId(999, map)).toBeNull();
    expect(classificationPath(4, map)).toEqual(["常用", "浏览器", "Edge"]);
    expect(classificationChain(4, map).map((node) => node.id)).toEqual([1, 2, 4]);
  });

  it("子类目相对顶级类目的路径用于条目副标题", () => {
    const map = buildClassificationMap(TREE);
    expect(itemSubPath(item({ id: 1, name: "A", classificationId: 4 }), map)).toEqual([
      "浏览器",
      "Edge",
    ]);
    expect(itemSubPath(item({ id: 2, name: "B", classificationId: 5 }), map)).toEqual([]);
    expect(itemSubPath(item({ id: 3, name: "C", classificationId: 999 }), map)).toEqual([]);
  });

  it("excludeSearch 对子类目同样生效（看祖先）", () => {
    const map = buildClassificationMap(TREE);
    expect(isExcludedFromSearch(3, map)).toBe(true);
    expect(isExcludedFromSearch(4, map)).toBe(false);
    expect(isExcludedFromSearch(2, map)).toBe(false);
  });

  it("按顶级类目分组，未归类垫底，组内按最近使用排序", () => {
    const map = buildClassificationMap(TREE);
    const items = [
      item({ id: 10, name: "工具A", classificationId: 5, data: { lastOpen: 10 } }),
      item({ id: 11, name: "Edge", classificationId: 4, data: { lastOpen: 5 } }),
      item({ id: 12, name: "常用B", classificationId: 1, data: { lastOpen: 99 } }),
      item({ id: 13, name: "孤儿", classificationId: 999 }),
    ];
    const groups = groupItemsByCategory(items, map);
    expect(groups.map((group) => group.key)).toEqual(["1", "5", UNCATEGORIZED_KEY]);
    expect(groups[0].label).toBe("常用");
    expect(groups[0].items.map((entry) => entry.name)).toEqual(["常用B", "Edge"]);
    expect(groups[2].label).toBe("");
    expect(groups[2].items.map((entry) => entry.name)).toEqual(["孤儿"]);
  });

  it("排序口径：最近使用 → 启动次数 → 手动顺序 → 名称", () => {
    const sorted = sortLauncherItems([
      item({ id: 1, name: "B" }),
      item({ id: 2, name: "A" }),
      item({ id: 3, name: "C", order: 1 }),
      item({ id: 4, name: "D", data: { openNumber: 5 } }),
      item({ id: 5, name: "E", data: { lastOpen: 100 } }),
    ]);
    expect(sorted.map((entry) => entry.name)).toEqual(["E", "D", "A", "B", "C"]);
  });

  it("搜索命中名称拼音首字母、备注与目标路径", () => {
    const target = item({ id: 1, name: "记事本", data: { target: "C:/Tools/notepad.exe" } });
    // 记事本 → 首字母 JSB / 全拼 jishiben
    expect(matchesItemQuery(target, "jsb")).toBe(true);
    expect(matchesItemQuery(target, "jishiben")).toBe(true);
    expect(matchesItemQuery(target, "notepad")).toBe(true);
    const remark = item({ id: 2, name: "AAA", data: { remark: "临时表格" } });
    expect(matchesItemQuery(remark, "表格")).toBe(true);
    expect(matchesItemQuery(item({ id: 3, name: "AAA" }), "zzz")).toBe(false);
  });

  it("搜索时排除 excludeSearch 类目，空关键词则不过滤", () => {
    const map = buildClassificationMap(TREE);
    const items = [
      item({ id: 1, name: "Edge", classificationId: 4 }),
      item({ id: 2, name: "Hidden", classificationId: 3 }),
    ];
    expect(filterItemsByQuery(items, "e", map).map((entry) => entry.name)).toEqual(["Edge"]);
    expect(filterItemsByQuery(items, "", map).map((entry) => entry.name)).toEqual([
      "Edge",
      "Hidden",
    ]);
  });

  it("分组条目过多时给出剩余条数而不是静默丢弃", () => {
    const map = buildClassificationMap(TREE);
    const items = Array.from({ length: 250 }, (_, index) =>
      item({ id: index + 1, name: `项${index}`, classificationId: index < 210 ? 1 : 5 }),
    );
    const [first, second] = groupItemsByCategory(items, map);
    expect([first.items.length, second.items.length]).toEqual([210, 40]);
    const preview = visibleGroupItems(first, false);
    expect(preview.items).toHaveLength(GROUP_PREVIEW_LIMIT);
    expect(preview.hidden).toBe(210 - GROUP_PREVIEW_LIMIT);
    expect(visibleGroupItems(first, true)).toEqual({ items: first.items, hidden: 0 });
    expect(visibleGroupItems(second, false).hidden).toBe(0);
  });

  it("折叠状态读写", () => {
    expect(readCollapsedGroups({ collapsedGroups: ["1", 2] })).toEqual(["1"]);
    expect(readCollapsedGroups({})).toEqual([]);
    expect(readCollapsedGroups(undefined)).toEqual([]);
    expect(toggleCollapsedGroup([], "1")).toEqual(["1"]);
    expect(toggleCollapsedGroup(["1"], "1")).toEqual([]);
    expect(toggleCollapsedGroup(["1"], "2")).toEqual(["1", "2"]);
  });

  it("本机文件搜索参数与启动模块同口径", () => {
    expect(buildFileSearchOptions("  report ")).toEqual({
      query: "report",
      limit: 20,
      drives: [],
      kind: "all",
      exts: [],
    });
  });
});
