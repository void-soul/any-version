import { describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUT_CONTEXT,
  findShortcutConflict,
  hotkeyFromEvent,
  isReservedShortcut,
  keyEvent,
  normalizeHotkey,
  resolveShortcut,
  toolShortcutKey,
  type ShortcutContext,
  type ShortcutOverrides,
} from "./screenshotShortcuts";

function ctx(overrides: Partial<ShortcutContext> = {}): ShortcutContext {
  return { ...DEFAULT_SHORTCUT_CONTEXT, ...overrides };
}

describe("screenshot shortcuts", () => {
  it("单键切换工具并忽略修饰键与重复按键", () => {
    expect(resolveShortcut(keyEvent("v"), ctx())).toEqual({ kind: "tool", tool: "select" });
    expect(resolveShortcut(keyEvent("R"), ctx())).toEqual({ kind: "tool", tool: "rect" });
    expect(resolveShortcut(keyEvent("e"), ctx())).toEqual({ kind: "tool", tool: "ellipse" });
    expect(resolveShortcut(keyEvent("a"), ctx())).toEqual({ kind: "tool", tool: "arrow" });
    expect(resolveShortcut(keyEvent("l"), ctx())).toEqual({ kind: "tool", tool: "line" });
    expect(resolveShortcut(keyEvent("p"), ctx())).toEqual({ kind: "tool", tool: "pen" });
    expect(resolveShortcut(keyEvent("m"), ctx())).toEqual({ kind: "tool", tool: "mosaic" });
    expect(resolveShortcut(keyEvent("t"), ctx())).toEqual({ kind: "tool", tool: "text" });
    expect(resolveShortcut(keyEvent("n"), ctx())).toEqual({ kind: "tool", tool: "number" });
    expect(resolveShortcut(keyEvent("r", { ctrlKey: true }), ctx())).toBeNull();
    expect(resolveShortcut(keyEvent("r", { altKey: true }), ctx())).toBeNull();
    expect(resolveShortcut(keyEvent("r", { repeat: true }), ctx())).toBeNull();
    expect(toolShortcutKey("rect")).toBe("R");
  });

  it("模式快捷键：长截图、录制、OCR、翻译、贴图", () => {
    expect(resolveShortcut(keyEvent("s"), ctx())).toEqual({ kind: "longShot" });
    expect(resolveShortcut(keyEvent("f"), ctx())).toEqual({ kind: "record" });
    expect(resolveShortcut(keyEvent("o"), ctx())).toEqual({ kind: "ocr" });
    expect(resolveShortcut(keyEvent("O", { shiftKey: true }), ctx())).toEqual({ kind: "translate" });
    expect(resolveShortcut(keyEvent("p", { ctrlKey: true }), ctx())).toEqual({ kind: "pin" });
    expect(resolveShortcut(keyEvent("f"), ctx({ recordMode: true }))).toEqual({ kind: "record" });
    expect(resolveShortcut(keyEvent("r"), ctx({ recordMode: true }))).toBeNull();
    expect(resolveShortcut(keyEvent("o"), ctx({ ocrOpen: true }))).toBeNull();
    expect(resolveShortcut(keyEvent("O", { shiftKey: true }), ctx({ ocrOpen: true }))).toBeNull();
    expect(resolveShortcut(keyEvent("s"), ctx({ recordMode: true }))).toBeNull();
  });

  it("录制进行中不响应快捷键；录像编辑模式仅保留标注与复制保存", () => {
    const recording = ctx({ recording: true });
    expect(resolveShortcut(keyEvent("r"), recording)).toBeNull();
    expect(resolveShortcut(keyEvent("Escape"), recording)).toBeNull();
    const recorded = ctx({ captureMode: false });
    expect(resolveShortcut(keyEvent("r"), recorded)).toEqual({ kind: "tool", tool: "rect" });
    expect(resolveShortcut(keyEvent("c", { ctrlKey: true }), recorded)).toEqual({ kind: "copy" });
    expect(resolveShortcut(keyEvent("s", { ctrlKey: true }), recorded)).toEqual({ kind: "save" });
    expect(resolveShortcut(keyEvent("f"), recorded)).toBeNull();
    expect(resolveShortcut(keyEvent("o"), recorded)).toBeNull();
    expect(resolveShortcut(keyEvent("p", { ctrlKey: true }), recorded)).toBeNull();
    expect(resolveShortcut(keyEvent("Escape"), recorded)).toEqual({ kind: "escape" });
  });

  it("编辑、预览、长截图进行中只响应 Esc", () => {    for (const state of [
      ctx({ editing: true }),
      ctx({ preview: true }),
      ctx({ longShotRunning: true }),
    ]) {
      expect(resolveShortcut(keyEvent("Escape"), state)).toEqual({ kind: "escape" });
      expect(resolveShortcut(keyEvent("r"), state)).toBeNull();
      expect(resolveShortcut(keyEvent("c", { ctrlKey: true }), state)).toBeNull();
    }
  });

  it("常规命令快捷键与删除", () => {
    expect(resolveShortcut(keyEvent("z", { ctrlKey: true }), ctx())).toEqual({ kind: "undo" });
    expect(resolveShortcut(keyEvent("z", { ctrlKey: true, shiftKey: true }), ctx())).toEqual({
      kind: "redo",
    });
    expect(resolveShortcut(keyEvent("y", { ctrlKey: true }), ctx())).toEqual({ kind: "redo" });
    expect(resolveShortcut(keyEvent("c", { ctrlKey: true }), ctx())).toEqual({ kind: "copy" });
    expect(resolveShortcut(keyEvent("s", { ctrlKey: true }), ctx())).toEqual({ kind: "save" });
    expect(resolveShortcut(keyEvent("C", { ctrlKey: true, shiftKey: true }), ctx())).toEqual({
      kind: "copyColor",
    });
    expect(resolveShortcut(keyEvent("Delete"), ctx())).toBeNull();
    expect(resolveShortcut(keyEvent("Delete"), ctx({ selectedId: 3 }))).toEqual({ kind: "delete" });
  });

  it("取色模式只响应取色相关按键并支持切换颜色格式", () => {
    const picking = ctx({ pickerActive: true });
    expect(resolveShortcut(keyEvent("i"), picking)).toEqual({ kind: "togglePicker" });
    expect(resolveShortcut(keyEvent("I", { shiftKey: true }), picking)).toEqual({
      kind: "cycleColorFormat",
    });
    expect(resolveShortcut(keyEvent("C", { ctrlKey: true, shiftKey: true }), picking)).toEqual({
      kind: "copyColor",
    });
    expect(resolveShortcut(keyEvent("r"), picking)).toBeNull();
    expect(resolveShortcut(keyEvent("Escape"), picking)).toEqual({ kind: "escape" });
    expect(resolveShortcut(keyEvent("I", { shiftKey: true }), ctx())).toEqual({
      kind: "cycleColorFormat",
    });
  });

  it("取色模式方向键逐像素微调取样点，Shift 加速为 10 像素", () => {
    const picking = ctx({ pickerActive: true });
    expect(resolveShortcut(keyEvent("ArrowUp"), picking)).toEqual({
      kind: "nudgeColor",
      dx: 0,
      dy: -1,
      step: 1,
    });
    expect(resolveShortcut(keyEvent("ArrowDown"), picking)).toEqual({
      kind: "nudgeColor",
      dx: 0,
      dy: 1,
      step: 1,
    });
    expect(resolveShortcut(keyEvent("ArrowLeft"), picking)).toEqual({
      kind: "nudgeColor",
      dx: -1,
      dy: 0,
      step: 1,
    });
    expect(resolveShortcut(keyEvent("ArrowRight", { shiftKey: true }), picking)).toEqual({
      kind: "nudgeColor",
      dx: 1,
      dy: 0,
      step: 10,
    });
    expect(resolveShortcut(keyEvent("ArrowUp", { repeat: true }), picking)).toEqual({
      kind: "nudgeColor",
      dx: 0,
      dy: -1,
      step: 1,
    });
    expect(resolveShortcut(keyEvent("ArrowUp"), ctx())).toBeNull();
    expect(resolveShortcut(keyEvent("ArrowUp", { ctrlKey: true }), picking)).toBeNull();
  });

  it("贴图编辑窗口不响应截图专属模式快捷键", () => {
    const edit = ctx({ captureMode: false });
    expect(resolveShortcut(keyEvent("r"), edit)).toEqual({ kind: "tool", tool: "rect" });
    expect(resolveShortcut(keyEvent("i"), edit)).toEqual({ kind: "togglePicker" });
    expect(resolveShortcut(keyEvent("s"), edit)).toBeNull();
    expect(resolveShortcut(keyEvent("f"), edit)).toBeNull();
    expect(resolveShortcut(keyEvent("o"), edit)).toBeNull();
    expect(resolveShortcut(keyEvent("p", { ctrlKey: true }), edit)).toBeNull();
  });

  it("支持改绑、禁用与按物理键位 code 匹配", () => {
    const overrides: ShortcutOverrides = { toolRect: "Ctrl+Shift+R", toolEllipse: "" };
    expect(resolveShortcut(keyEvent("r"), ctx(), overrides)).toBeNull();
    expect(resolveShortcut(keyEvent("R", { ctrlKey: true, shiftKey: true }), ctx(), overrides)).toEqual({
      kind: "tool",
      tool: "rect",
    });
    expect(resolveShortcut(keyEvent("e"), ctx(), overrides)).toBeNull();
    // 禁用不影响其他动作与 Esc
    expect(resolveShortcut(keyEvent("a"), ctx(), overrides)).toEqual({ kind: "tool", tool: "arrow" });
    expect(resolveShortcut(keyEvent("Escape"), ctx(), overrides)).toEqual({ kind: "escape" });
    // 真实键盘事件按 code 解析（不受输入法/键盘布局影响）
    expect(hotkeyFromEvent(keyEvent("я", { code: "KeyR" }))).toBe("R");
    expect(resolveShortcut(keyEvent("я", { code: "KeyR", ctrlKey: true, shiftKey: true }), ctx(), overrides)).toEqual({
      kind: "tool",
      tool: "rect",
    });
    expect(normalizeHotkey("shift+ctrl+z")).toBe("Ctrl+Shift+Z");
    expect(toolShortcutKey("rect", overrides)).toBe("Ctrl+Shift+R");
    expect(toolShortcutKey("ellipse", overrides)).toBe("");
  });

  it("取色器快捷键可改绑", () => {
    const picking = ctx({ pickerActive: true });
    const overrides: ShortcutOverrides = { togglePicker: "Q" };
    expect(resolveShortcut(keyEvent("q"), picking, overrides)).toEqual({ kind: "togglePicker" });
    expect(resolveShortcut(keyEvent("i"), picking, overrides)).toBeNull();
    expect(resolveShortcut(keyEvent("I", { shiftKey: true }), picking, overrides)).toEqual({
      kind: "cycleColorFormat",
    });
  });

  it("历史别名仅在默认键位时生效", () => {
    expect(resolveShortcut(keyEvent("z", { ctrlKey: true, shiftKey: true }), ctx())).toEqual({ kind: "redo" });
    expect(resolveShortcut(keyEvent("Backspace"), ctx({ selectedId: 2 }))).toEqual({ kind: "delete" });
    const overrides: ShortcutOverrides = { redo: "Ctrl+Shift+R", delete: "X" };
    expect(resolveShortcut(keyEvent("z", { ctrlKey: true, shiftKey: true }), ctx(), overrides)).toBeNull();
    expect(resolveShortcut(keyEvent("y", { ctrlKey: true }), ctx(), overrides)).toBeNull();
    expect(resolveShortcut(keyEvent("r", { ctrlKey: true, shiftKey: true }), ctx(), overrides)).toEqual({ kind: "redo" });
    expect(resolveShortcut(keyEvent("Backspace"), ctx({ selectedId: 2 }), overrides)).toBeNull();
    expect(resolveShortcut(keyEvent("X"), ctx({ selectedId: 2 }), overrides)).toEqual({ kind: "delete" });
  });

  it("冲突检测覆盖主键位与默认别名", () => {
    expect(findShortcutConflict({}, "toolRect", "S")).toBe("longShot");
    expect(findShortcutConflict({}, "toolRect", "r")).toBeNull();
    expect(findShortcutConflict({}, "toolRect", "Backspace")).toBe("delete");
    expect(findShortcutConflict({ delete: "X" }, "toolRect", "Backspace")).toBeNull();
    expect(findShortcutConflict({}, "undo", "Ctrl+Shift+Z")).toBe("redo");
    expect(isReservedShortcut("Shift+Up")).toBe(true);
    expect(isReservedShortcut("Esc")).toBe(true);
    expect(isReservedShortcut("A")).toBe(false);
  });
});
