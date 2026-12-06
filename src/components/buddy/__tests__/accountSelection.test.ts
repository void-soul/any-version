import { describe, expect, it } from "vitest";
import { isAllSelected, toggleSelectAll, toggleSelection } from "../accountSelection";

describe("三个账号页签共用的勾选逻辑", () => {
  it("勾选与取消勾选只影响目标行", () => {
    const selected = toggleSelection(new Set(["a"]), "b");
    expect([...selected].sort()).toEqual(["a", "b"]);
    expect([...toggleSelection(selected, "a")]).toEqual(["b"]);
    // 原集合不被就地修改（三个页签共用同一份状态来源）
    expect([...selected].sort()).toEqual(["a", "b"]);
  });

  it("全选按当前列表逐个比对，而不是按数量猜", () => {
    // 勾了列表之外的一个账号：不算全选，全选应补齐列表内全部
    expect([...toggleSelectAll(new Set(["outside"]), ["a", "b"])].sort()).toEqual(["a", "b"]);
    // 列表内的都勾上了：再按一次清空
    expect(toggleSelectAll(new Set(["a", "b"]), ["a", "b"]).size).toBe(0);
    // 空列表没有可全选的东西
    expect(toggleSelectAll(new Set(["a"]), []).size).toBe(0);
  });

  it("isAllSelected 只在列表非空且全部命中时为真", () => {
    expect(isAllSelected(new Set(["a", "b"]), ["a", "b"])).toBe(true);
    expect(isAllSelected(new Set(["a"]), ["a", "b"])).toBe(false);
    expect(isAllSelected(new Set(["a"]), [])).toBe(false);
  });
});
