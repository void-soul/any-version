import type { ToolKind } from "./annotationModel";

export type ShortcutAction =
  | { kind: "escape" }
  | { kind: "undo" }
  | { kind: "redo" }
  | { kind: "copy" }
  | { kind: "save" }
  | { kind: "copyColor" }
  | { kind: "delete" }
  | { kind: "tool"; tool: ToolKind }
  | { kind: "togglePicker" }
  | { kind: "cycleColorFormat" }
  | { kind: "nudgeColor"; dx: number; dy: number; step: number }
  | { kind: "longShot" }
  | { kind: "record" }
  | { kind: "ocr" }
  | { kind: "translate" }
  | { kind: "pin" };

export interface ShortcutKeyEvent {
  key: string;
  /** 真实键盘事件的物理键位；存在时优先按 code 解析，避免输入法/布局影响。 */
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  repeat: boolean;
}

export interface ShortcutContext {
  editing: boolean;
  ocrOpen: boolean;
  preview: boolean;
  recordMode: boolean;
  /** 录制进行中：浮层隐藏，不响应任何快捷键。 */
  recording: boolean;
  longShotRunning: boolean;
  pickerActive: boolean;
  captureMode: boolean;
  selectedId: number | null;
}

export type ShortcutActionId =
  | "toolSelect"
  | "toolRect"
  | "toolEllipse"
  | "toolArrow"
  | "toolLine"
  | "toolPen"
  | "toolMosaic"
  | "toolText"
  | "toolNumber"
  | "undo"
  | "redo"
  | "copy"
  | "save"
  | "delete"
  | "pin"
  | "longShot"
  | "record"
  | "ocr"
  | "translate"
  | "togglePicker"
  | "cycleColorFormat"
  | "copyColor";

export type ShortcutGroup = "tools" | "edit" | "capture" | "picker";

export interface ShortcutDefinition {
  id: ShortcutActionId;
  /** 默认键位（HotkeyRecorder 统一格式，如 "Ctrl+Z" / "F"）。 */
  defaultHotkey: string;
  labelKey: string;
  group: ShortcutGroup;
  action: ShortcutAction;
  /** 默认键位下额外兼容的历史别名；用户改绑后别名失效。 */
  aliases?: string[];
}

/** 可配置的截图模块内快捷键（设置页按此表渲染，resolveShortcut 按此表匹配）。 */
export const SHORTCUT_DEFINITIONS: ReadonlyArray<ShortcutDefinition> = [
  { id: "toolSelect", defaultHotkey: "V", labelKey: "screenshot.toolSelect", group: "tools", action: { kind: "tool", tool: "select" } },
  { id: "toolRect", defaultHotkey: "R", labelKey: "screenshot.toolRect", group: "tools", action: { kind: "tool", tool: "rect" } },
  { id: "toolEllipse", defaultHotkey: "E", labelKey: "screenshot.toolEllipse", group: "tools", action: { kind: "tool", tool: "ellipse" } },
  { id: "toolArrow", defaultHotkey: "A", labelKey: "screenshot.toolArrow", group: "tools", action: { kind: "tool", tool: "arrow" } },
  { id: "toolLine", defaultHotkey: "L", labelKey: "screenshot.toolLine", group: "tools", action: { kind: "tool", tool: "line" } },
  { id: "toolPen", defaultHotkey: "P", labelKey: "screenshot.toolPen", group: "tools", action: { kind: "tool", tool: "pen" } },
  { id: "toolMosaic", defaultHotkey: "M", labelKey: "screenshot.toolMosaic", group: "tools", action: { kind: "tool", tool: "mosaic" } },
  { id: "toolText", defaultHotkey: "T", labelKey: "screenshot.toolText", group: "tools", action: { kind: "tool", tool: "text" } },
  { id: "toolNumber", defaultHotkey: "N", labelKey: "screenshot.toolNumber", group: "tools", action: { kind: "tool", tool: "number" } },
  { id: "undo", defaultHotkey: "Ctrl+Z", labelKey: "screenshot.undo", group: "edit", action: { kind: "undo" } },
  {
    id: "redo",
    defaultHotkey: "Ctrl+Y",
    labelKey: "screenshot.redo",
    group: "edit",
    action: { kind: "redo" },
    aliases: ["Ctrl+Shift+Z"],
  },
  { id: "copy", defaultHotkey: "Ctrl+C", labelKey: "screenshot.copy", group: "edit", action: { kind: "copy" } },
  { id: "save", defaultHotkey: "Ctrl+S", labelKey: "screenshot.save", group: "edit", action: { kind: "save" } },
  {
    id: "delete",
    defaultHotkey: "Delete",
    labelKey: "screenshot.shortcutDelete",
    group: "edit",
    action: { kind: "delete" },
    aliases: ["Backspace"],
  },
  { id: "pin", defaultHotkey: "Ctrl+P", labelKey: "screenshot.pin", group: "capture", action: { kind: "pin" } },
  { id: "longShot", defaultHotkey: "S", labelKey: "screenshot.longShot", group: "capture", action: { kind: "longShot" } },
  { id: "record", defaultHotkey: "F", labelKey: "screenshot.record", group: "capture", action: { kind: "record" } },
  { id: "ocr", defaultHotkey: "O", labelKey: "screenshot.toolOcr", group: "capture", action: { kind: "ocr" } },
  { id: "translate", defaultHotkey: "Shift+O", labelKey: "screenshot.toolTranslate", group: "capture", action: { kind: "translate" } },
  { id: "togglePicker", defaultHotkey: "I", labelKey: "screenshot.toolPick", group: "picker", action: { kind: "togglePicker" } },
  {
    id: "cycleColorFormat",
    defaultHotkey: "Shift+I",
    labelKey: "screenshot.colorFormat",
    group: "picker",
    action: { kind: "cycleColorFormat" },
  },
  {
    id: "copyColor",
    defaultHotkey: "Ctrl+Shift+C",
    labelKey: "screenshot.shortcutCopyColor",
    group: "picker",
    action: { kind: "copyColor" },
  },
];

/** 用户覆盖表：动作 id -> 热键字符串；缺省 = 用默认键位，空串 = 禁用该快捷键。 */
export type ShortcutOverrides = Record<string, string>;

const MODIFIER_ORDER = ["Ctrl", "Alt", "Shift", "Win"] as const;

export const DEFAULT_SHORTCUT_BINDINGS: Readonly<Record<string, string>> = Object.fromEntries(
  SHORTCUT_DEFINITIONS.map((def) => [def.id, normalizeHotkey(def.defaultHotkey)]),
);

function normalizeModifier(token: string): string | null {
  switch (token.toLowerCase()) {
    case "ctrl":
    case "control":
      return "Ctrl";
    case "alt":
      return "Alt";
    case "shift":
      return "Shift";
    case "win":
    case "meta":
    case "cmd":
    case "command":
      return "Win";
    default:
      return null;
  }
}

function normalizeKeyToken(token: string): string {
  if (token.length === 1) return token.toUpperCase();
  const lower = token.toLowerCase();
  if (lower === "esc" || lower === "escape") return "Esc";
  if (lower === "arrowup" || lower === "up") return "Up";
  if (lower === "arrowdown" || lower === "down") return "Down";
  if (lower === "arrowleft" || lower === "left") return "Left";
  if (lower === "arrowright" || lower === "right") return "Right";
  if (lower === "space" || lower === "spacebar") return "Space";
  if (lower === "backspace") return "Backspace";
  if (lower === "delete" || lower === "del") return "Delete";
  if (lower === "insert") return "Insert";
  if (lower === "enter" || lower === "return") return "Enter";
  if (lower === "tab") return "Tab";
  if (lower === "home") return "Home";
  if (lower === "end") return "End";
  if (lower === "pageup") return "PageUp";
  if (lower === "pagedown") return "PageDown";
  const fkey = /^f([1-9]|1[0-2])$/i.exec(token);
  if (fkey) return `F${fkey[1]}`;
  return token;
}

/** 归一化热键字符串（修饰键顺序 Ctrl+Alt+Shift+Win，单字符大写）。空串保持为空。 */
export function normalizeHotkey(hotkey: string): string {
  const trimmed = hotkey.trim();
  if (!trimmed) return "";
  const mods = new Set<string>();
  let key = "";
  for (const part of trimmed.split("+")) {
    const token = part.trim();
    if (!token) continue;
    const modifier = normalizeModifier(token);
    if (modifier) mods.add(modifier);
    else key = normalizeKeyToken(token);
  }
  if (!key) return "";
  const ordered: string[] = [];
  for (const modifier of MODIFIER_ORDER) if (mods.has(modifier)) ordered.push(modifier);
  ordered.push(key);
  return ordered.join("+");
}

const CODE_KEY_MAP: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  NumpadEnter: "Enter",
  Tab: "Tab",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Backquote: "`",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Escape: "Esc",
};

function keyTokenFromCode(code: string): string {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;
  return CODE_KEY_MAP[code] ?? "";
}

function keyTokenFromKey(key: string): string {
  if (key.length === 1) return key.toUpperCase();
  if (key === "Escape") return "Esc";
  return normalizeKeyToken(key);
}

/** 把键盘事件转成与 HotkeyRecorder 一致的归一化热键字符串（如 "Ctrl+Shift+C" / "F1"）。 */
export function hotkeyFromEvent(event: ShortcutKeyEvent): string {
  const fromCode = event.code ? keyTokenFromCode(event.code) : "";
  const key = fromCode || keyTokenFromKey(event.key);
  if (!key) return "";
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Win");
  if (!parts.includes(key)) parts.push(key);
  return parts.join("+");
}

/** 方向键（取色微调）与 Esc 固定不可改绑。 */
export function isReservedShortcut(hotkey: string): boolean {
  const normalized = normalizeHotkey(hotkey);
  if (!normalized) return false;
  const key = normalized.split("+").pop() ?? "";
  return key === "Up" || key === "Down" || key === "Left" || key === "Right" || key === "Esc";
}

export function hasShortcutOverride(
  overrides: ShortcutOverrides | null | undefined,
  id: ShortcutActionId,
): boolean {
  return Boolean(overrides) && Object.prototype.hasOwnProperty.call(overrides, id);
}

/** 某动作当前生效的归一化热键（空串表示已被用户禁用）。 */
export function bindingFor(
  overrides: ShortcutOverrides | null | undefined,
  id: ShortcutActionId,
): string {
  if (hasShortcutOverride(overrides, id)) {
    return normalizeHotkey(overrides?.[id] ?? "");
  }
  return DEFAULT_SHORTCUT_BINDINGS[id] ?? "";
}

/** 某动作当前匹配的全部键位（主键位 + 默认键位下的历史别名）。 */
export function actionHotkeys(
  overrides: ShortcutOverrides | null | undefined,
  id: ShortcutActionId,
): string[] {
  const def = SHORTCUT_DEFINITIONS.find((item) => item.id === id);
  if (!def) return [];
  const binding = bindingFor(overrides, id);
  if (!binding) return [];
  const keys = [binding];
  if (binding === DEFAULT_SHORTCUT_BINDINGS[id]) {
    for (const alias of def.aliases ?? []) keys.push(normalizeHotkey(alias));
  }
  return keys;
}

/** 检查把 `hotkey` 绑定给 `id` 时会与哪个其他动作冲突；无冲突返回 null。 */
export function findShortcutConflict(
  overrides: ShortcutOverrides | null | undefined,
  id: ShortcutActionId,
  hotkey: string,
): ShortcutActionId | null {
  const target = normalizeHotkey(hotkey);
  if (!target) return null;
  for (const def of SHORTCUT_DEFINITIONS) {
    if (def.id === id) continue;
    if (actionHotkeys(overrides, def.id).includes(target)) return def.id;
  }
  return null;
}

function toolIdFor(tool: ToolKind): ShortcutActionId | undefined {
  return SHORTCUT_DEFINITIONS.find(
    (def) => def.action.kind === "tool" && def.action.tool === tool,
  )?.id;
}

/** 工具按钮提示中展示的快捷键键位（空串表示已禁用）。 */
export function toolShortcutKey(
  tool: ToolKind,
  overrides?: ShortcutOverrides | null,
): string {
  const id = toolIdFor(tool);
  return id ? bindingFor(overrides, id) : "";
}

/** 方向键对应的取样点微调方向（大小写不敏感）；非方向键返回 null。 */
export function arrowNudge(key: string): { dx: number; dy: number } | null {
  switch (key.toLowerCase()) {
    case "arrowup":
      return { dx: 0, dy: -1 };
    case "arrowdown":
      return { dx: 0, dy: 1 };
    case "arrowleft":
      return { dx: -1, dy: 0 };
    case "arrowright":
      return { dx: 1, dy: 0 };
    default:
      return null;
  }
}

const PICKER_ACTIONS: ShortcutActionId[] = ["togglePicker", "cycleColorFormat", "copyColor"];
const GENERIC_ACTIONS: ShortcutActionId[] = [
  "undo",
  "redo",
  "copy",
  "save",
  "delete",
  "togglePicker",
  "cycleColorFormat",
  "copyColor",
];
const TOOL_ACTIONS: ShortcutActionId[] = SHORTCUT_DEFINITIONS.filter(
  (def) => def.action.kind === "tool",
).map((def) => def.id);
const CAPTURE_ACTIONS: ShortcutActionId[] = ["pin", "longShot", "record", "ocr", "translate"];
const OCR_OPEN_ACTIONS: ShortcutActionId[] = ["undo", "redo", "copy", "save", "copyColor"];
const RECORD_MODE_ACTIONS: ShortcutActionId[] = [
  "undo",
  "redo",
  "copy",
  "save",
  "copyColor",
  "record",
];

function matchShortcut(
  pressed: string,
  event: ShortcutKeyEvent,
  overrides: ShortcutOverrides | null | undefined,
  allowed: ShortcutActionId[],
): ShortcutAction | null {
  if (!pressed) return null;
  const hasModifier = event.ctrlKey || event.altKey || event.shiftKey || event.metaKey;
  if (event.repeat && !hasModifier) return null;
  for (const def of SHORTCUT_DEFINITIONS) {
    if (!allowed.includes(def.id)) continue;
    if (!actionHotkeys(overrides, def.id).includes(pressed)) continue;
    return { ...def.action } as ShortcutAction;
  }
  return null;
}

/** 根据键盘事件与当前界面状态解析快捷键动作（纯函数，可按用户覆盖表改绑）。 */
export function resolveShortcut(
  event: ShortcutKeyEvent,
  ctx: ShortcutContext,
  overrides?: ShortcutOverrides | null,
): ShortcutAction | null {
  if (ctx.recording) return null;
  if (event.key === "Escape" || event.code === "Escape") return { kind: "escape" };
  if (ctx.editing || ctx.preview || ctx.longShotRunning) return null;

  const pressed = hotkeyFromEvent(event);
  if (ctx.pickerActive) {
    if (!event.ctrlKey && !event.altKey && !event.metaKey) {
      const arrow = arrowNudge(event.key);
      if (arrow) return { kind: "nudgeColor", ...arrow, step: event.shiftKey ? 10 : 1 };
    }
    return matchShortcut(pressed, event, overrides, PICKER_ACTIONS);
  }
  if (ctx.ocrOpen) return matchShortcut(pressed, event, overrides, OCR_OPEN_ACTIONS);
  if (ctx.recordMode) return matchShortcut(pressed, event, overrides, RECORD_MODE_ACTIONS);

  const allowed: ShortcutActionId[] = [...TOOL_ACTIONS, ...GENERIC_ACTIONS];
  if (ctx.captureMode) allowed.push(...CAPTURE_ACTIONS);
  if (ctx.selectedId === null) {
    const index = allowed.indexOf("delete");
    if (index >= 0) allowed.splice(index, 1);
  }
  return matchShortcut(pressed, event, overrides, allowed);
}

export const DEFAULT_SHORTCUT_CONTEXT: ShortcutContext = {
  editing: false,
  ocrOpen: false,
  preview: false,
  recordMode: false,
  recording: false,
  longShotRunning: false,
  pickerActive: false,
  captureMode: true,
  selectedId: null,
};

export function keyEvent(
  key: string,
  modifiers: Partial<Omit<ShortcutKeyEvent, "key">> = {},
): ShortcutKeyEvent {
  return {
    key,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    repeat: false,
    ...modifiers,
  };
}
