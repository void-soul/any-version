import { describe, expect, it } from "vitest";
import { actionLabel, dedupeSections, isDangerClass } from "../pageActions";

describe("右键菜单条目", () => {
  it("有文字的按钮用文字，图标和符号按钮用提示文案", () => {
    expect(actionLabel("  保存  配置 ", "保存全部配置", "")).toBe("保存 配置");
    expect(actionLabel("\n仅显示组件\n有组件时隐藏图标", "", "")).toBe("仅显示组件");
    expect(actionLabel("", "删除", "")).toBe("删除");
    expect(actionLabel("×", "关闭标签", "")).toBe("关闭标签");
    expect(actionLabel("12", "", "查看 12 条")).toBe("查看 12 条");
  });

  it("没有可读名称的按钮不收录，过长的名称截断", () => {
    expect(actionLabel("", "", "")).toBe("");
    expect(actionLabel("⋯", "", "")).toBe("");
    expect(actionLabel("", "#ff2d95", "")).toBe("");
    expect(actionLabel("很长".repeat(40), "简短说明", "")).toBe("简短说明");
    expect(actionLabel("很长".repeat(40), "", "")).toHaveLength(36);
  });

  it("识别危险操作的配色", () => {
    expect(isDangerClass("p-1 text-rose-300")).toBe(true);
    expect(isDangerClass("ui-btn ui-btn-danger px-3")).toBe(true);
    expect(isDangerClass("p-1 hover:text-red-400")).toBe(true);
    expect(isDangerClass("shared-row bordered px-3")).toBe(false);
  });

  it("同名操作保留离右键位置最近的一个，空分组不留分隔线", () => {
    const entry = (label: string) => ({ label, run: () => {} });
    const near = entry("删除");
    const sections = dedupeSections([[near], [entry("删除")], [entry("刷新"), entry("删除")]]);
    expect(sections.map((s) => s.map((e) => e.label))).toEqual([["删除"], ["刷新"]]);
    expect(sections[0][0]).toBe(near);
  });
});
