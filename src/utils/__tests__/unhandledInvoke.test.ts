import { describe, expect, it, vi } from "vitest";
vi.mock("../../components/shared/Toast", () => ({ toast: vi.fn() }));
import { createUnhandledInvokeFilter } from "../unhandledInvoke";

describe("createUnhandledInvokeFilter", () => {
  it("reports backend string errors and ignores library errors", () => {
    const filter = createUnhandledInvokeFilter(() => 0);
    expect(filter("数据库已锁定")).toBe("数据库已锁定");
    expect(filter(new Error("Canceled"))).toBeNull();
    expect(filter(Object.assign(new Error("Database is locked"), { rawMessage: "数据库已锁定" }))).toBe("Database is locked");
    expect(filter(undefined)).toBeNull();
    expect(filter("  ")).toBeNull();
  });

  it("throttles repeats of the same message only", () => {
    let now = 0;
    const filter = createUnhandledInvokeFilter(() => now);
    expect(filter("a")).toBe("a");
    now = 3000;
    expect(filter("a")).toBeNull();
    expect(filter("b")).toBe("b");
    now = 30_000;
    expect(filter("a")).toBe("a");
  });
});
