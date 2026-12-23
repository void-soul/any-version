import { describe, expect, it } from "vitest";
import { applyCheckResults } from "../itemChecks";
import type { Item } from "../types";

const item = (id: number, exists?: boolean): Item => ({
  id, classificationId: 1, name: `项目${id}`, itemType: 0, data: { exists, icon: "old" },
  shortcutKey: null, globalShortcutKey: false, order: id,
});

describe("applyCheckResults", () => {
  it("检测后立即能数出无效项目，恢复的项目清除无效标记", () => {
    const next = applyCheckResults([item(1), item(2, false)], [
      { itemId: 1, exists: false, name: "项目1" },
      { itemId: 2, exists: true, name: "项目2", icon: "new", title: "新标题" },
    ]);
    expect(next.filter((entry) => entry.data.exists === false).map((entry) => entry.id)).toEqual([1]);
    expect(next[0].data.icon).toBe("old");
    expect(next[1]).toMatchObject({ name: "新标题", data: { exists: true, icon: "new" } });
  });

  it("中途停止时未检测的项目保持原样", () => {
    const items = [item(1), item(2, false)];
    const next = applyCheckResults(items, [{ itemId: 1, exists: true, name: "项目1" }]);
    expect(next[1]).toBe(items[1]);
    expect(applyCheckResults(items, [])).toBe(items);
  });
});
