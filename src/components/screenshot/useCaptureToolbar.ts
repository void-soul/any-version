import type { Dispatch, SetStateAction } from "react";
import {
  redo,
  renumberAll,
  stepNumber,
  undo,
  type HistoryState,
  type ToolKind,
} from "./annotationModel";
import { setArrowStyle } from "./arrowModel";
import type { ColorFormat } from "./colorFormat";
import type { ShortcutOverrides } from "./screenshotShortcuts";
import type { ScreenshotToolbarProps } from "./ScreenshotToolbar";
import type { ImageActions } from "./useImageActions";

interface CaptureToolbarOptions {
  shortcuts: ShortcutOverrides | null;
  tool: ToolKind;
  onToolChange: (tool: ToolKind) => void;
  color: string;
  onColorChange: (color: string) => void;
  colorFormat: ColorFormat;
  onCycleColorFormat: () => void;
  picking: boolean;
  onTogglePicker: () => void;
  strokeWidth: number;
  onStrokeWidthChange: (width: number) => void;
  arrowDashed: boolean;
  setArrowDashed: (dashed: boolean) => void;
  arrowCurved: boolean;
  setArrowCurved: (curved: boolean) => void;
  history: HistoryState;
  setHistory: Dispatch<SetStateAction<HistoryState>>;
  selectedId: number | null;
  actions: ImageActions;
  statusExtra: string;
  recorded: boolean;
  recordMode: boolean;
  setRecordMode: Dispatch<SetStateAction<boolean>>;
  recordFormat: "mp4" | "gif";
  setRecordFormat: Dispatch<SetStateAction<"mp4" | "gif">>;
  recordCursor: boolean;
  setRecordCursor: Dispatch<SetStateAction<boolean>>;
  recordClickEffect: boolean;
  setRecordClickEffect: Dispatch<SetStateAction<boolean>>;
  onStartRecord: () => void;
  onOcr: () => void;
  onTranslate: () => void;
  onLongShot: () => void;
  onCancel: () => void;
}

/** 生成底部标注工具栏 props（含选中编号/箭头样式派生与撤销重做绑定）。 */
export function useCaptureToolbar(options: CaptureToolbarOptions): ScreenshotToolbarProps {
  const { history, setHistory, selectedId, actions, statusExtra } = options;
  const selectedAnn = history.annotations.find((item) => item.id === selectedId) ?? null;
  const selectedNumberAnn = selectedAnn && selectedAnn.kind === "number" ? selectedAnn : null;
  const selectedNumber = selectedNumberAnn ? selectedNumberAnn.number ?? null : null;
  const hasNumbers = history.annotations.some((item) => item.kind === "number");
  const selectedArrow = selectedAnn && selectedAnn.kind === "arrow" ? selectedAnn : null;

  const handleArrowDashedChange = (dashed: boolean) => {
    options.setArrowDashed(dashed);
    if (selectedArrow) setHistory((h) => setArrowStyle(h, selectedArrow.id, { dashed }));
  };
  const handleArrowCurvedChange = (curved: boolean) => {
    options.setArrowCurved(curved);
    if (selectedArrow) setHistory((h) => setArrowStyle(h, selectedArrow.id, { curved }));
  };

  return {
    shortcuts: options.shortcuts,
    tool: options.tool,
    onToolChange: options.onToolChange,
    color: options.color,
    onColorChange: options.onColorChange,
    colorFormat: options.colorFormat,
    onCycleColorFormat: options.onCycleColorFormat,
    picking: options.picking,
    onTogglePicker: options.onTogglePicker,
    strokeWidth: options.strokeWidth,
    onStrokeWidthChange: options.onStrokeWidthChange,
    arrowStyleVisible: options.tool === "arrow" || Boolean(selectedArrow),
    arrowDashed: selectedArrow ? Boolean(selectedArrow.dashed) : options.arrowDashed,
    arrowCurved: selectedArrow ? Boolean(selectedArrow.curved) : options.arrowCurved,
    onArrowDashedChange: handleArrowDashedChange,
    onArrowCurvedChange: handleArrowCurvedChange,
    canUndo: history.past.length > 0,
    canRedo: history.future.length > 0,
    onUndo: () => setHistory(undo),
    onRedo: () => setHistory(redo),
    selectedNumber,
    hasNumbers,
    onStepNumber: (delta) => {
      if (selectedNumberAnn) setHistory((h) => stepNumber(h, selectedNumberAnn.id, delta));
    },
    onRenumber: () => setHistory(renumberAll),
    recordFormat: options.recordFormat,
    onRecordFormatChange: options.setRecordFormat,
    recordCursor: options.recordCursor,
    onToggleRecordCursor: options.setRecordCursor,
    recordClickEffect: options.recordClickEffect,
    onToggleRecordClickEffect: options.setRecordClickEffect,
    recordMode: options.recordMode,
    recorded: options.recorded,
    progress: actions.progress,
    onEnterRecordMode: () => options.setRecordMode(true),
    onExitRecordMode: () => options.setRecordMode(false),
    onStartRecord: options.onStartRecord,
    onOcr: options.onOcr,
    onTranslate: options.onTranslate,
    onLongShot: options.onLongShot,
    busy: actions.busy,
    status: actions.status || statusExtra,
    onCopy: () => void actions.copy(),
    onCopyFile: () => void actions.copyFile(),
    onSave: () => void actions.save(),
    onSaveAs: () => void actions.saveAs(),
    onPin: () => void actions.pin(),
    onCancel: options.onCancel,
  };
}
