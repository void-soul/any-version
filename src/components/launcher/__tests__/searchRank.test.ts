import { describe, expect, it } from "vitest";
import { launcherMatchRank, rankLauncherItems } from "../searchRank";
import type { ItemData } from "../types";

const item = (name: string, data: ItemData = {}) => ({ name, data });

describe("rankLauncherItems", () => {
  it("名称越准越靠前，备注与路径命中垫底", () => {
    const items = [
      item("Player", { target: "C:/code/player.exe", openNumber: 99 }),
      item("AAA", { remark: "code 工具" }),
      item("VS Code"),
      item("Codex"),
      item("Code"),
    ];
    expect(rankLauncherItems(items, "code").map((entry) => entry.name)).toEqual([
      "Code", "Codex", "VS Code", "AAA", "Player",
    ]);
  });

  it("同档按启动次数、最近启动排序，再同分保持原顺序", () => {
    const items = [
      item("note a"), item("note b"),
      item("note c", { lastOpen: 5 }), item("note d", { openNumber: 3 }),
    ];
    expect(rankLauncherItems(items, "note").map((entry) => entry.name)).toEqual([
      "note d", "note c", "note a", "note b",
    ]);
  });

  it("支持拼音首字母与全拼，未命中返回 null", () => {
    expect(launcherMatchRank(item("微信"), "wx")).toBe(2);
    expect(launcherMatchRank(item("微信"), "WeiXin")).toBe(2);
    expect(launcherMatchRank(item("企业微信"), "wx")).toBe(3);
    expect(launcherMatchRank(item("微信"), "zzz")).toBeNull();
    expect(rankLauncherItems([item("微信")], "  ")).toEqual([]);
  });
});
