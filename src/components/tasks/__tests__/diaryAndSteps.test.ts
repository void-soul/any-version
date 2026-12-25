import { describe, expect, it } from "vitest";
import type { TaskNote, TaskStep } from "../types";
import { diaryStats, filterAndSortNotes, noteTone, weekdayOf } from "../taskDiary";
import {
  STEP_ROOT_ID,
  collectStepSubtreeIds,
  computeStepAutoLayout,
  normalizeStepInput,
  resolveStepPosition,
  stepLayoutNodes,
} from "../taskSteps";

function note(id: string, overrides: Partial<TaskNote> = {}): TaskNote {
  return {
    id,
    taskId: "t1",
    content: id,
    noteDate: "2026-12-01",
    createdAt: "2026-12-01T10:00:00Z",
    updatedAt: "2026-12-01T10:00:00Z",
    isMilestone: false,
    isKeyPoint: false,
    ...overrides,
  };
}

function step(id: string, parentId: string | null = null, overrides: Partial<TaskStep> = {}): TaskStep {
  return {
    id,
    taskId: "t1",
    parentId,
    text: id,
    sortOrder: 0,
    posX: null,
    posY: null,
    createdAt: "2026-12-01T00:00:00Z",
    updatedAt: "2026-12-01T00:00:00Z",
    ...overrides,
  };
}

describe("task diary filtering and tones", () => {
  const notes = [
    note("n1", { noteDate: "2026-12-01", createdAt: "2026-12-01T08:00:00Z" }),
    note("m1", { noteDate: "2026-12-03", isMilestone: true }),
    note("k1", { noteDate: "2026-12-02", isKeyPoint: true }),
    note("b1", { noteDate: "2026-12-02", createdAt: "2026-12-02T12:00:00Z", isMilestone: true, isKeyPoint: true }),
  ];

  it("computes total/milestone/keyPoint stats independently", () => {
    expect(diaryStats(notes)).toEqual({ total: 4, milestone: 2, keyPoint: 2 });
  });

  it("filters by independent flags and sorts by diary date desc", () => {
    expect(filterAndSortNotes(notes, "all").map((n) => n.id)).toEqual(["m1", "b1", "k1", "n1"]);
    expect(filterAndSortNotes(notes, "milestone").map((n) => n.id)).toEqual(["m1", "b1"]);
    expect(filterAndSortNotes(notes, "keyPoint").map((n) => n.id)).toEqual(["b1", "k1"]);
    expect(notes.map((n) => n.id)).toEqual(["n1", "m1", "k1", "b1"]);
  });

  it("maps note tones and weekday labels safely", () => {
    expect(noteTone({ isMilestone: false, isKeyPoint: false })).toBe("plain");
    expect(noteTone({ isMilestone: true, isKeyPoint: false })).toBe("milestone");
    expect(noteTone({ isMilestone: false, isKeyPoint: true })).toBe("keyPoint");
    expect(noteTone({ isMilestone: true, isKeyPoint: true })).toBe("both");
    expect(weekdayOf("not-a-date", "zh-CN")).toBe("");
    expect(weekdayOf("2026-12-25", "zh-CN")).toContain("五");
  });
});

describe("task step layout and single-line rules", () => {
  it("normalizes newlines and caps text at 120 characters", () => {
    expect(normalizeStepInput("  第一行\n第二行\t\t第三列  ")).toBe("第一行 第二行 第三列");
    expect(Array.from(normalizeStepInput("字".repeat(200)))).toHaveLength(120);
    expect(normalizeStepInput(" \n\t ")).toBe("");
  });

  it("attaches top-level and orphan steps under virtual root for tree layout", () => {
    const steps = [step("a"), step("b", "a"), step("orphan", "ghost")];
    const layoutNodes = stepLayoutNodes(steps);
    expect(layoutNodes[0]).toEqual({ id: STEP_ROOT_ID, parentId: null });
    expect(layoutNodes[1]).toEqual({ id: "a", parentId: STEP_ROOT_ID });
    expect(layoutNodes[3]).toEqual({ id: "orphan", parentId: STEP_ROOT_ID });

    const auto = computeStepAutoLayout(steps, "lr");
    expect(auto.positions.size).toBe(3);
    const aPos = auto.positions.get("a")!;
    const bPos = auto.positions.get("b")!;
    expect(bPos.x).toBeGreaterThan(aPos.x);

    const manual = resolveStepPosition(step("a", null, { posX: 500, posY: -20 }), aPos);
    expect(manual).toEqual({ x: 500, y: -20 });
    expect(resolveStepPosition(step("a"), aPos)).toEqual(aPos);
  });

  it("collects subtree ids safely even with cycle-like bad data", () => {
    const steps = [step("a"), step("b", "a"), step("c", "b"), step("d")];
    expect(collectStepSubtreeIds(steps, "a").sort()).toEqual(["a", "b", "c"]);
    expect(collectStepSubtreeIds(steps, "d")).toEqual(["d"]);
  });
});
