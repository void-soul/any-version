import { describe, expect, it } from "vitest";
import { STATUS_META, STATUS_ORDER, type TaskItem, type TaskStatus } from "../types";
import {
  buildVisibleRows,
  candidateParentOptions,
  collectCollapsibleIds,
  matchesFilter,
} from "../taskTree";

function item(id: string, overrides: Partial<TaskItem> = {}): TaskItem {
  return {
    id,
    title: id,
    status: "not_started",
    parentId: null,
    scheduledDate: null,
    sortOrder: 0,
    createdAt: `2026-12-${id.replace(/\D/g, "").padStart(2, "0") || "01"}T00:00:00Z`,
    updatedAt: "2026-12-01T00:00:00Z",
    completedAt: null,
    noteCount: 0,
    milestoneCount: 0,
    color: null,
    ...overrides,
  };
}

describe("three task statuses", () => {
  it("only exposes not_started, completed, archived with i18n metadata", () => {
    expect(STATUS_ORDER).toEqual(["not_started", "completed", "archived"]);
    for (const s of STATUS_ORDER) {
      expect(STATUS_META[s as TaskStatus].key).toMatch(/^taskPlan\.status/);
    }
  });

  it("filters archived out by default while other filters match exactly", () => {
    expect(matchesFilter("archived", "default")).toBe(false);
    expect(matchesFilter("not_started", "default")).toBe(true);
    expect(matchesFilter("completed", "completed")).toBe(true);
    expect(matchesFilter("not_started", "completed")).toBe(false);
  });
});

describe("outline tree", () => {
  const tree = [
    item("1", { title: "父任务", sortOrder: 1 }),
    item("2", { title: "子任务A", parentId: "1", sortOrder: 2 }),
    item("3", { title: "孙任务", parentId: "2", sortOrder: 3 }),
    item("4", { title: "已完成根任务", status: "completed", sortOrder: 4 }),
    item("5", { title: "归档任务", status: "archived", sortOrder: 5 }),
  ];

  it("builds hierarchy with depth and collapses children", () => {
    const rows = buildVisibleRows(tree, { filter: "default" });
    expect(rows.map((r) => [r.task.id, r.depth])).toEqual([
      ["1", 0],
      ["2", 1],
      ["3", 2],
      ["4", 0],
    ]);
    expect(rows[0].hasChildren).toBe(true);
    expect(rows[0].childCount).toBe(1);

    const collapsed = buildVisibleRows(tree, {
      filter: "default",
      collapsedIds: new Set(["1"]),
    });
    expect(collapsed.map((r) => r.task.id)).toEqual(["1", "4"]);
  });

  it("keeps ancestor context when a child matches search or status filter", () => {
    const searched = buildVisibleRows(tree, { filter: "default", search: "孙任务" });
    expect(searched.map((r) => r.task.id)).toEqual(["1", "2", "3"]);
    expect(searched[0].contextOnly).toBe(true);
    expect(searched[2].contextOnly).toBe(false);

    const completed = buildVisibleRows(tree, { filter: "completed" });
    expect(completed.map((r) => r.task.id)).toEqual(["4"]);
  });

  it("never infinite-loops on cyclic data and never drops orphan tasks", () => {
    const cyclic = [
      item("a", { parentId: "b" }),
      item("b", { parentId: "a" }),
      item("c", { parentId: "ghost" }),
    ];
    const rows = buildVisibleRows(cyclic, { filter: "all" });
    expect(rows.map((r) => r.task.id).sort()).toEqual(["a", "b", "c"]);
  });

  it("candidateParentOptions excludes self and descendants", () => {
    const opts = candidateParentOptions(tree, "1").map((o) => o.task.id);
    expect(opts).not.toContain("1");
    expect(opts).not.toContain("2");
    expect(opts).not.toContain("3");
    expect(opts).toContain("4");
  });

  it("collectCollapsibleIds returns only branch tasks for collapse-all", () => {
    expect(collectCollapsibleIds(tree)).toEqual(["1", "2"]);
    expect(collectCollapsibleIds([])).toEqual([]);
    expect(collectCollapsibleIds([item("solo", { noteCount: 3 })])).toEqual([]);
  });

  it("collapsing every branch id leaves only root rows and keeps noteCount", () => {
    const withNotes = [
      ...tree,
      item("9", { title: "带备注根", noteCount: 4, sortOrder: 9 }),
    ];
    const collapsed = new Set(collectCollapsibleIds(withNotes));
    const rows = buildVisibleRows(withNotes, {
      filter: "default",
      collapsedIds: collapsed,
    });
    expect(rows.map((r) => r.task.id)).toEqual(["1", "4", "9"]);
    expect(rows[0].hasChildren).toBe(true);
    expect(rows[2].task.noteCount).toBe(4);
  });
});
