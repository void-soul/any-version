import { describe, expect, it } from "vitest";
import { normalizeTaskColor, TASK_COLOR_PRESETS, taskRowStyle } from "../taskColor";

describe("taskColor", () => {
  it("normalizes 3-digit and 6-digit hex colors", () => {
    expect(normalizeTaskColor("#ABC")).toBe("#aabbcc");
    expect(normalizeTaskColor("  #38BDF8 ")).toBe("#38bdf8");
  });

  it("rejects invalid values", () => {
    expect(normalizeTaskColor(null)).toBeNull();
    expect(normalizeTaskColor("")).toBeNull();
    expect(normalizeTaskColor("red")).toBeNull();
    expect(normalizeTaskColor("#12345")).toBeNull();
    expect(normalizeTaskColor("#gggggg")).toBeNull();
  });

  it("presets all pass validation", () => {
    for (const preset of TASK_COLOR_PRESETS) expect(normalizeTaskColor(preset)).toBe(preset);
  });

  it("builds translucent row styles for list and widget rows", () => {
    const plain = taskRowStyle("#38bdf8");
    expect(plain).toEqual({ backgroundColor: "rgba(56, 189, 248, 0.2)", borderColor: "rgba(56, 189, 248, 0.35)" });
    const selected = taskRowStyle("#38bdf8", true);
    expect(selected).toEqual({ backgroundColor: "rgba(56, 189, 248, 0.34)" });
    expect(taskRowStyle(null)).toBeUndefined();
    expect(taskRowStyle("bad")).toBeUndefined();
  });
});
