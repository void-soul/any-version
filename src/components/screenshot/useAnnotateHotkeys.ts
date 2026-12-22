import { useEffect, useRef } from "react";
import type { ToolKind } from "./annotationModel";
import { resolveShortcut, type ShortcutOverrides } from "./screenshotShortcuts";

export interface AnnotateHotkeysOptions {
  editing: boolean;
  ocrOpen: boolean;
  qrOpen?: boolean;
  preview: boolean;
  recordMode: boolean;
  recording?: boolean;
  longShotRunning?: boolean;
  pickerActive?: boolean;
  captureMode?: boolean;
  selectedId: number | null;
  /** 用户自定义快捷键覆盖表（缺省 = 默认键位）。 */
  shortcutOverrides?: ShortcutOverrides | null;
  onCancelEdit: () => void;
  onCloseOcr: () => void;
  onCloseQr?: () => void;
  onQuit: () => void;
  /** Esc 逐级返回：关闭编辑/弹层/取色/录制模式后调用（缺省直接退出）。 */
  onEscapeBack?: () => void;
  /** Enter：返回 true 表示已消费（如闭合多边形草稿）。 */
  onEnter?: () => boolean;
  /** Backspace/Delete：返回 true 表示已消费（如撤销多边形草稿顶点）。 */
  onRemoveDraftPoint?: () => boolean;
  onExitRecordMode: () => void;
  onToggleRecordMode?: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onCopy: () => void;
  onSave: () => void;
  onDeleteSelected: () => void;
  onExitPicker?: () => void;
  onToolChange?: (tool: ToolKind) => void;
  onTogglePicker?: () => void;
  onCycleColorFormat?: () => void;
  onCopyColor?: () => void;
  onNudgeColor?: (dx: number, dy: number, step: number) => void;
  onLongShot?: () => void;
  onOcr?: () => void;
  onTranslate?: () => void;
  onPin?: () => void;
}

/** 标注阶段全局快捷键（捕获阶段监听，输入框内不拦截）。回调每次渲染更新但监听只挂一次。 */
export function useAnnotateHotkeys(options: AnnotateHotkeysOptions): void {
  const latest = useRef(options);
  latest.current = options;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const o = latest.current;
      if (event.isComposing) return;
      const target = event.target as HTMLElement | null;
      if (
        !target ||
        target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "SELECT" ||
        target.isContentEditable
      ) {
        return;
      }
      if (event.key === "Enter" && o.onEnter?.()) {
        event.preventDefault();
        return;
      }
      if (
        (event.key === "Backspace" || event.key === "Delete") &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        o.onRemoveDraftPoint?.()
      ) {
        event.preventDefault();
        return;
      }
      const action = resolveShortcut(
        event,
        {
          editing: o.editing,
          ocrOpen: o.ocrOpen,
          preview: o.preview,
          recordMode: o.recordMode,
          recording: o.recording ?? false,
          longShotRunning: o.longShotRunning ?? false,
          pickerActive: o.pickerActive ?? false,
          captureMode: o.captureMode ?? true,
          selectedId: o.selectedId,
        },
        o.shortcutOverrides,
      );
      if (!action) return;
      if (action.kind === "escape") {
        event.preventDefault();
        if (o.editing) o.onCancelEdit();
        else if (o.qrOpen && o.onCloseQr) o.onCloseQr();
        else if (o.pickerActive) (o.onExitPicker ?? o.onTogglePicker)?.();
        else if (o.ocrOpen) o.onCloseOcr();
        else if (o.recordMode) o.onExitRecordMode();
        else if (o.onEscapeBack) o.onEscapeBack();
        else o.onQuit();
        return;
      }
      switch (action.kind) {
        case "undo":
          event.preventDefault();
          o.onUndo();
          break;
        case "redo":
          event.preventDefault();
          o.onRedo();
          break;
        case "copy":
          event.preventDefault();
          o.onCopy();
          break;
        case "save":
          event.preventDefault();
          o.onSave();
          break;
        case "copyColor":
          event.preventDefault();
          o.onCopyColor?.();
          break;
        case "delete":
          event.preventDefault();
          o.onDeleteSelected();
          break;
        case "tool":
          event.preventDefault();
          if (o.pickerActive) (o.onExitPicker ?? o.onTogglePicker)?.();
          o.onToolChange?.(action.tool);
          break;
        case "togglePicker":
          event.preventDefault();
          o.onTogglePicker?.();
          break;
        case "cycleColorFormat":
          event.preventDefault();
          o.onCycleColorFormat?.();
          break;
        case "nudgeColor":
          event.preventDefault();
          o.onNudgeColor?.(action.dx, action.dy, action.step);
          break;
        case "longShot":
          event.preventDefault();
          o.onLongShot?.();
          break;
        case "record":
          event.preventDefault();
          if (o.onToggleRecordMode) o.onToggleRecordMode();
          else if (o.recordMode) o.onExitRecordMode();
          break;
        case "ocr":
          event.preventDefault();
          o.onOcr?.();
          break;
        case "translate":
          event.preventDefault();
          o.onTranslate?.();
          break;
        case "pin":
          event.preventDefault();
          o.onPin?.();
          break;
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}
