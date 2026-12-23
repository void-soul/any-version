import { describe, expect, it } from "vitest";
import { formatVersionLabel } from "./versionLabel";

describe("formatVersionLabel", () => {
  it("已带 v 前缀的版本号不再重复加 v（NCS 的 v3.4.3 曾显示成 vv3.4.3）", () => {
    expect(formatVersionLabel("v3.4.3")).toBe("v3.4.3");
    expect(formatVersionLabel("v2.9.0-nRF54H20-1")).toBe("v2.9.0-nRF54H20-1");
    expect(formatVersionLabel("v3.4.3 (LTS)")).toBe("v3.4.3 (LTS)");
  });

  it("没有 v 前缀的补一个", () => {
    expect(formatVersionLabel("3.4.3")).toBe("v3.4.3");
    expect(formatVersionLabel("24.15.0")).toBe("v24.15.0");
    expect(formatVersionLabel("26.0.2+10")).toBe("v26.0.2+10");
    expect(formatVersionLabel("1.29.380")).toBe("v1.29.380");
  });

  it("空值返回空串", () => {
    expect(formatVersionLabel("")).toBe("");
    expect(formatVersionLabel("   ")).toBe("");
    expect(formatVersionLabel(null)).toBe("");
    expect(formatVersionLabel(undefined)).toBe("");
  });

  it("只有 v + 数字才当版本号前缀，字母开头的不动", () => {
    expect(formatVersionLabel("vim")).toBe("vvim");
    expect(formatVersionLabel("Ghidra_12.1.4_build")).toBe("vGhidra_12.1.4_build");
  });
});
