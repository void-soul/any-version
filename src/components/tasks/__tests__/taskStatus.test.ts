import { describe, expect, it } from "vitest";
import {
  ACTIVE_STATUSES, STATUS_META, STATUS_ORDER, progressForStatus, statusFromProgress,
} from "../types";

describe("task status and progress", () => {
  it("derives the three active statuses from progress", () => {
    expect(statusFromProgress(0)).toBe("not_started");
    expect(statusFromProgress(1)).toBe("in_progress");
    expect(statusFromProgress(99)).toBe("in_progress");
    expect(statusFromProgress(100)).toBe("completed");
  });

  it("clamps progress when an explicit status is chosen", () => {
    expect(progressForStatus("not_started", 70)).toBe(0);
    expect(progressForStatus("completed", 20)).toBe(100);
    expect(progressForStatus("in_progress", 100)).toBe(1);
    expect(progressForStatus("in_progress", 0)).toBe(1);
    expect(progressForStatus("in_progress", 45)).toBe(45);
  });

  it("freezes progress for deleted and abandoned tasks", () => {
    expect(progressForStatus("deleted", 35)).toBe(35);
    expect(progressForStatus("abandoned", 80)).toBe(80);
    expect(ACTIVE_STATUSES).not.toContain("deleted");
    expect(ACTIVE_STATUSES).not.toContain("abandoned");
  });

  it("exposes i18n keys for all five statuses", () => {
    expect(STATUS_ORDER).toHaveLength(5);
    for (const status of STATUS_ORDER) {
      expect(STATUS_META[status].key).toMatch(/^taskPlan\./);
    }
  });
});
