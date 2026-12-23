import { describe, expect, it } from "vitest";
import type { DesktopItem } from "./desktopApi";
import {
  ALL_TAB,
  EMPTY_CONTAINER_CONFIG,
  UNGROUPED_TAB,
  assignItem,
  createGroup,
  deleteGroup,
  parseContainerConfig,
  pruneConfig,
  renameGroup,
  reorderVisible,
  tabOfItem,
  visibleItems,
  type ContainerConfig,
} from "./containerGroups";

function item(name: string, kind = "file"): DesktopItem {
  return {
    path: `C:\\Users\\u\\Desktop\\${name}`,
    name,
    kind,
    source: "user",
    modifiedMs: 0,
    size: 0,
  };
}

function configWithGroups(): ContainerConfig {
  let config = createGroup(EMPTY_CONTAINER_CONFIG, "工作", "g-work");
  config = createGroup(config, "资料", "g-docs");
  return config;
}

describe("parseContainerConfig", () => {
  it("非对象或空值回退为空配置", () => {
    expect(parseContainerConfig(null)).toEqual(EMPTY_CONTAINER_CONFIG);
    expect(parseContainerConfig("x")).toEqual(EMPTY_CONTAINER_CONFIG);
    expect(parseContainerConfig([])).toEqual(EMPTY_CONTAINER_CONFIG);
    expect(parseContainerConfig({})).toEqual(EMPTY_CONTAINER_CONFIG);
  });

  it("过滤损坏分组、重复 id、无效归属与重复顺序项", () => {
    const parsed = parseContainerConfig({
      groups: [
        { id: " g1 ", name: " 工作 " },
        { id: "g1", name: "重复" },
        { id: "", name: "无 id" },
        { id: "g2", name: "   " },
        { id: 3, name: "类型错" },
        null,
      ],
      assignments: {
        "C:\\a": "g1",
        "C:\\b": "missing",
        "C:\\c": 5,
      },
      order: ["C:\\a", "C:\\a", "", 7, "C:\\b"],
    });
    expect(parsed).toEqual({
      groups: [{ id: "g1", name: "工作" }],
      assignments: { "C:\\a": "g1" },
      order: ["C:\\a", "C:\\b"],
    });
  });
});

describe("分组增删改", () => {
  it("新建分组会裁剪名称、拒绝空名与忽略大小写的重名", () => {
    const base = configWithGroups();
    expect(createGroup(base, "   ")).toBe(base);
    expect(createGroup(base, "工作")).toBe(base);
    expect(createGroup(base, "Work")).not.toBe(base);
    let config = createGroup(EMPTY_CONTAINER_CONFIG, "  A  ", "g1");
    expect(config.groups).toEqual([{ id: "g1", name: "A" }]);
    config = createGroup(config, "B", "g1");
    expect(config.groups).toHaveLength(2);
    expect(config.groups[1].id).not.toBe("g1");
    expect(config.groups[1].name).toBe("B");
  });

  it("重命名拒绝空名与和其它分组重名，允许修改自身", () => {
    const base = configWithGroups();
    expect(renameGroup(base, "g-work", "  ")).toBe(base);
    expect(renameGroup(base, "g-work", "资料")).toBe(base);
    const next = renameGroup(base, "g-work", "  项目  ");
    expect(next).not.toBe(base);
    expect(next.groups.find((g) => g.id === "g-work")?.name).toBe("项目");
    expect(next.groups.find((g) => g.id === "g-docs")?.name).toBe("资料");
  });

  it("删除分组后组内成员回到未分组，其它分组不受影响", () => {
    const a = item("a.txt");
    const b = item("b.txt");
    let config = configWithGroups();
    config = assignItem(config, a.path, "g-work");
    config = assignItem(config, b.path, "g-docs");
    const next = deleteGroup(config, "g-work");
    expect(next.groups.map((g) => g.id)).toEqual(["g-docs"]);
    expect(next.assignments).toEqual({ [b.path]: "g-docs" });
    expect(tabOfItem(next, a.path)).toBe(UNGROUPED_TAB);
    expect(deleteGroup(next, "missing")).toBe(next);
  });

  it("assignItem 支持移回未分组并校验目标分组", () => {
    const file = item("a.txt");
    let config = configWithGroups();
    config = assignItem(config, file.path, "g-work");
    expect(config.assignments[file.path]).toBe("g-work");
    expect(assignItem(config, file.path, "missing")).toBe(config);
    expect(assignItem(config, "", "g-work")).toBe(config);
    expect(assignItem(config, file.path, null).assignments).toEqual({});
    expect(assignItem(config, file.path, ALL_TAB).assignments).toEqual({});
    expect(assignItem(config, file.path, UNGROUPED_TAB).assignments).toEqual({});
  });
});

describe("pruneConfig", () => {
  it("清理已不存在的路径，无变化时返回原引用", () => {
    const a = item("a.txt");
    const b = item("b.txt");
    let config = configWithGroups();
    config = assignItem(config, a.path, "g-work");
    config = assignItem(config, b.path, "g-docs");
    config = { ...config, order: [a.path, b.path] };
    const existing = new Set([a.path]);
    const pruned = pruneConfig(config, existing);
    expect(pruned.assignments).toEqual({ [a.path]: "g-work" });
    expect(pruned.order).toEqual([a.path]);
    expect(pruneConfig(pruned, existing)).toBe(pruned);
  });
});

describe("visibleItems", () => {
  it("按标签过滤、按名称搜索并应用手动顺序", () => {
    const a = item("a.txt");
    const b = item("B.md");
    const c = item("c.png");
    let config = configWithGroups();
    config = assignItem(config, b.path, "g-work");
    config = { ...config, order: [c.path] };
    const all = visibleItems([a, b, c], config, ALL_TAB, "");
    expect(all.map((x) => x.name)).toEqual(["c.png", "a.txt", "B.md"]);
    const work = visibleItems([a, b, c], config, "g-work", "");
    expect(work.map((x) => x.name)).toEqual(["B.md"]);
    const ungrouped = visibleItems([a, b, c], config, UNGROUPED_TAB, "");
    expect(ungrouped.map((x) => x.name)).toEqual(["c.png", "a.txt"]);
    const searched = visibleItems([a, b, c], config, ALL_TAB, "  b.");
    expect(searched.map((x) => x.name)).toEqual(["B.md"]);
    expect(visibleItems([a, b, c], config, "missing", "")).toEqual([]);
  });
});

describe("reorderVisible", () => {
  it("把拖拽项插到目标项之前，并补齐缺失的可见项", () => {
    expect(reorderVisible(["a", "b", "c"], ["a", "b", "c"], "c", "a")).toEqual(["c", "a", "b"]);
    expect(reorderVisible([], ["a", "b", "c"], "c", "b")).toEqual(["a", "c", "b"]);
    expect(reorderVisible(["a"], ["a", "b", "c"], "b", "c")).toEqual(["a", "b", "c"]);
    expect(reorderVisible(["a", "b"], ["a", "b"], "a", "a")).toEqual(["a", "b"]);
    expect(reorderVisible(["a", "b"], ["a", "b"], "", "a")).toEqual(["a", "b"]);
    expect(reorderVisible(["x", "a", "b"], ["a", "b", "c"], "c", "a")).toEqual(["x", "c", "a", "b"]);
  });
});
