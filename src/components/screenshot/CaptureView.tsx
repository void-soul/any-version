import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { redo, undo, type Rect } from "./annotationModel";
import CaptureOverlays from "./CaptureOverlays";
import SelectionBarsLayer from "./SelectionBarsLayer";
import {
  cancelScreenshot,
  type ScreenshotMonitor,
  type ScreenshotSessionInfo,
} from "./api";
import { renderSelectionPng, renderVideoOverlay } from "./exportImage";
import LongShotFrame from "./LongShotFrame";
import LongShotPreview from "./LongShotPreview";
import { bindingFor } from "./screenshotShortcuts";
import { localWindowRects, rectToCss } from "./selectionGeometry";
import { selectionBounds, selectionSignature } from "./selectionShape";
import SelectionHintBar from "./SelectionHintBar";
import SelectionPanel from "./SelectionPanel";
import { useAnnotateEditor } from "./useAnnotateEditor";
import { useAnnotateHotkeys } from "./useAnnotateHotkeys";
import { useCaptureCommands } from "./useCaptureCommands";
import { useCapturePointer } from "./useCapturePointer";
import { useCaptureRecording } from "./useCaptureRecording";
import { useCaptureScene } from "./useCaptureScene";
import { useCaptureToolbar } from "./useCaptureToolbar";
import { useColorSampler } from "./useColorSampler";
import { useImageActions } from "./useImageActions";
import { useLongShot } from "./useLongShot";
import { useQrAutoScan } from "./useQrAutoScan";
import { useRecordedPlayback } from "./useRecordedPlayback";
import { useScreenshotShortcutOverrides } from "./useScreenshotShortcuts";
import { useSelectionEditor } from "./useSelectionEditor";

interface CaptureViewProps {
  monitor: ScreenshotMonitor;
  bg: ImageBitmap;
  info: ScreenshotSessionInfo;
  uiScale: number;
}

const quietClose = () => {
  void cancelScreenshot().catch((err) => console.warn("[screenshot] 关闭浮层失败", err));
};

/**
 * 截图统一界面：框选、选区调整与标注同屏进行（左侧竖向调整面板 + 底部标注栏），
 * 选区出现即自动检测二维码，无需再点「标注」确认进入下一步。
 */
export default function CaptureView({ monitor, bg, info, uiScale: initialUiScale }: CaptureViewProps) {
  const { t } = useTranslation();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [uiScale, setUiScale] = useState(initialUiScale);
  const [viewport, setViewport] = useState({ w: window.innerWidth, h: window.innerHeight });
  const [notice, setNotice] = useState("");
  const [noticeError, setNoticeError] = useState(false);
  const [ocrRequest, setOcrRequest] = useState<{ png: string; autoTranslate: boolean } | null>(null);

  const shortcutOverrides = useScreenshotShortcutOverrides();
  const windows = useMemo(() => localWindowRects(info.windows, monitor), [info.windows, monitor]);
  const notify = (message: string, isError: boolean) => {
    setNotice(message);
    setNoticeError(isError);
  };
  const resetAnnotationsRef = useRef<() => void>(() => undefined);
  const {
    recordMode,
    setRecordMode,
    recordFormat,
    setRecordFormat,
    recordCursor,
    setRecordCursor,
    recordClickEffect,
    setRecordClickEffect,
    recording,
    recorded,
    statusMessage: recordStatus,
    statusSeq: recordStatusSeq,
    startRecord,
  } = useCaptureRecording(monitor);

  // 取色激活时由下方指针分发先行拦截，这里不重复依赖取色状态。
  const selectionEditor = useSelectionEditor({
    monitor,
    windows,
    uiScale,
    canvasRef,
    picking: false,
    notify,
    onNewSelection: () => resetAnnotationsRef.current(),
  });
  const {
    selection,
    kind,
    polygonDraft,
    polygonHover,
    creating,
    hovered,
    cursor,
    changeKind,
    setCornerRadius,
    setBoundsField,
    handleBack: selectionBack,
    handleEnter,
    removeLastDraftPoint,
    handlePointerDown: onSelectionPointerDown,
    handlePointerMove: onSelectionPointerMove,
    handlePointerUp: onSelectionPointerUp,
    handleDoubleClick: onSelectionDoubleClick,
  } = selectionEditor;
  const hasSelection = selection !== null && !creating && polygonDraft.length === 0;
  const crop = useMemo<Rect>(
    () => (selection ? selectionBounds(selection) : { x: 0, y: 0, width: 0, height: 0 }),
    [selection],
  );

  const {
    inputRef,
    history,
    setHistory,
    tool,
    setTool,
    color,
    setColor,
    colorFormat,
    cycleColorFormat,
    applyPickedColor,
    strokeWidth,
    setStrokeWidth,
    arrowDashed,
    setArrowDashed,
    arrowCurved,
    setArrowCurved,
    selectedId,
    setSelectedId,
    draft,
    editing,
    editingRef,
    updateEditing,
    cancelEditing,
    commitEditing,
    handlePointerDown: onAnnotatePointerDown,
    handlePointerMove: onAnnotatePointerMove,
    handlePointerUp: onAnnotatePointerUp,
    handleDoubleClick: onAnnotateDoubleClick,
    removeSelected,
    reset: resetAnnotations,
  } = useAnnotateEditor({
    bg,
    crop,
    shape: selection,
    uiScale,
    disabled: !hasSelection || recordMode || recording,
    canvasRef,
    drawScene: false,
  });
  resetAnnotationsRef.current = resetAnnotations;

  const playback = useRecordedPlayback(recorded, monitor, crop, bg);
  const effectiveBg = playback.liveBg ?? bg;
  const colorSampler = useColorSampler(effectiveBg, applyPickedColor);

  useEffect(() => {
    if (!selection) resetAnnotationsRef.current();
  }, [selection]);

  useEffect(() => {
    const onResize = () => setViewport({ w: window.innerWidth, h: window.innerHeight });
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas && canvas.clientWidth > 0) {
      const ratio = canvas.width / canvas.clientWidth;
      if (ratio > 0 && Math.abs(ratio - uiScale) > 0.01) setUiScale(ratio);
    }
  }, [canvasRef, monitor.width, uiScale]);

  const pinRect = {
    x: monitor.x + Math.round(crop.x),
    y: monitor.y + Math.round(crop.y),
    width: Math.max(1, Math.round(crop.width)),
    height: Math.max(1, Math.round(crop.height)),
  };
  const actions = useImageActions(() => {
    if (recorded) {
      const overlay = renderVideoOverlay(recorded.width, recorded.height, crop, history.annotations, bg);
      return { pngBase64: overlay.pngBase64, video: { mosaics: overlay.mosaics } };
    }
    return renderSelectionPng(bg, crop, history.annotations, selection);
  }, pinRect);
  const { setStatus } = actions;
  useEffect(() => {
    if (recordStatusSeq > 0) setStatus(recordStatus);
  }, [recordStatus, recordStatusSeq, setStatus]);
  const longShot = useLongShot(monitor, crop);
  const qr = useQrAutoScan(
    hasSelection && selection && !recorded && !recordMode ? selectionSignature(selection) : "",
    () => (selection && hasSelection ? renderSelectionPng(bg, crop, [], selection) : null),
  );

  const {
    handleOcr,
    handleLongShot,
    handleRecord,
    handleCopyColor,
    handleToolChange,
    handleColorChange,
    togglePicker,
    handleBack,
  } = useCaptureCommands({
    t,
    selection,
    hasSelection,
    crop,
    bg,
    annotations: history.annotations,
    setStatus,
    longShot,
    startRecord,
    recorded: Boolean(recorded),
    sampler: colorSampler,
    color,
    colorFormat,
    setTool,
    setColor,
    setNotice,
    setNoticeError,
    setOcrRequest,
    selectedId,
    setSelectedId,
    selectionBack,
    beforeLongShot: commitEditing,
    onQuit: quietClose,
  });

  useAnnotateHotkeys({
    editing: editing !== null,
    ocrOpen: ocrRequest !== null,
    qrOpen: qr.visible,
    preview: Boolean(longShot.result),
    recordMode,
    recording,
    captureMode: !recorded,
    longShotRunning: longShot.running,
    pickerActive: colorSampler.picking,
    selectedId,
    shortcutOverrides,
    onCancelEdit: cancelEditing,
    onExitPicker: colorSampler.stopPicking,
    onCloseOcr: () => setOcrRequest(null),
    onCloseQr: qr.dismiss,
    onQuit: quietClose,
    onEscapeBack: handleBack,
    onEnter: handleEnter,
    onRemoveDraftPoint: removeLastDraftPoint,
    onExitRecordMode: () => setRecordMode(false),
    onToggleRecordMode: () => { if (selection) setRecordMode((value) => !value); },
    onUndo: () => setHistory(undo),
    onRedo: () => setHistory(redo),
    onCopy: () => { if (selection) void actions.copy(); },
    onSave: () => { if (selection) void actions.save(); },
    onDeleteSelected: removeSelected,
    onToolChange: (next) => { if (selection) handleToolChange(next); },
    onTogglePicker: togglePicker,
    onCycleColorFormat: cycleColorFormat,
    onCopyColor: handleCopyColor,
    onNudgeColor: colorSampler.nudgeSample,
    onLongShot: () => { if (selection && !actions.busy) handleLongShot(); },
    onOcr: () => { if (selection && !actions.busy) handleOcr(false); },
    onTranslate: () => { if (selection && !actions.busy) handleOcr(true); },
    onPin: () => { if (selection) void actions.pin(); },
  });

  useCaptureScene({
    canvasRef,
    hasSelection,
    selection,
    bg: effectiveBg,
    crop,
    annotations: history.annotations,
    draft,
    selectedId,
    uiScale,
    recorded: Boolean(recorded),
    recordMode,
    tool,
    hovered,
    polygonDraft,
    polygonHover,
    creating,
    bgRevision: playback.revision,
  });

  const pointer = useCapturePointer({
    canvasRef,
    picking: colorSampler.picking,
    pickAt: colorSampler.pickAt,
    moveSample: colorSampler.moveSample,
    clearSample: colorSampler.clearSample,
    recordMode,
    recorded: Boolean(recorded),
    hasSelection,
    selection,
    tool,
    uiScale,
    isEditing: editing !== null,
    commitEditing,
    selectedId,
    setSelectedId,
    annotations: history.annotations,
    polygonDraft,
    selectionHandlers: {
      down: onSelectionPointerDown,
      move: onSelectionPointerMove,
      up: onSelectionPointerUp,
      doubleClick: onSelectionDoubleClick,
    },
    annotateHandlers: {
      down: onAnnotatePointerDown,
      move: onAnnotatePointerMove,
      up: onAnnotatePointerUp,
      doubleClick: onAnnotateDoubleClick,
    },
  });
  const toolbar = useCaptureToolbar({
    shortcuts: shortcutOverrides,
    tool,
    onToolChange: handleToolChange,
    color,
    onColorChange: handleColorChange,
    colorFormat,
    onCycleColorFormat: cycleColorFormat,
    picking: colorSampler.picking,
    onTogglePicker: colorSampler.togglePicking,
    strokeWidth,
    onStrokeWidthChange: setStrokeWidth,
    arrowDashed,
    setArrowDashed,
    arrowCurved,
    setArrowCurved,
    history,
    setHistory,
    selectedId,
    actions,
    statusExtra: playback.error || longShot.error,
    recorded: Boolean(recorded),
    recordMode,
    setRecordMode,
    recordFormat,
    setRecordFormat,
    recordCursor,
    setRecordCursor,
    recordClickEffect,
    setRecordClickEffect,
    onStartRecord: handleRecord,
    onOcr: () => handleOcr(false),
    onTranslate: () => handleOcr(true),
    onLongShot: handleLongShot,
    onCancel: quietClose,
  });

  const pickerKey = bindingFor(shortcutOverrides, "togglePicker");
  const pickerLabel = pickerKey
    ? `${t("screenshot.toolPick")} (${pickerKey})`
    : t("screenshot.toolPick");
  const hintText = colorSampler.picking
    ? t("screenshot.colorPickHint")
    : polygonDraft.length > 0 || (kind === "polygon" && !selection)
      ? t("screenshot.polygonHint")
      : kind === "free"
        ? t("screenshot.freeHint")
        : t("screenshot.selectHint");
  const cursorStyle = colorSampler.picking
    ? "crosshair"
    : recordMode
      ? "default"
      : recorded
        ? tool !== "select"
          ? "crosshair"
          : "default"
        : hasSelection && tool !== "select"
          ? "crosshair"
          : cursor;

  if (recording) {
    return <div style={{ position: "fixed", inset: 0, background: "transparent" }} />;
  }

  if (longShot.result) {
    return (
      <LongShotPreview
        monitor={monitor}
        crop={crop}
        result={longShot.result}
        uiScale={uiScale}
        error={longShot.error}
      />
    );
  }

  if (longShot.running) {
    return (
      <LongShotFrame
        crop={crop}
        uiScale={uiScale}
        previewBase64={longShot.previewBase64}
        compositeHeight={longShot.height}
      />
    );
  }

  return (
    <div
      style={{ position: "fixed", inset: 0, background: "#000", cursor: cursorStyle }}
      onContextMenu={(event) => {
        event.preventDefault();
        if (ocrRequest) {
          setOcrRequest(null);
          return;
        }
        if (qr.visible) {
          qr.dismiss();
          return;
        }
        if (colorSampler.picking) {
          colorSampler.stopPicking();
          return;
        }
        if (editingRef.current) {
          cancelEditing();
          return;
        }
        if (recordMode) {
          setRecordMode(false);
          return;
        }
        handleBack();
      }}
    >
      <canvas
        ref={canvasRef}
        width={monitor.width}
        height={monitor.height}
        style={{ width: "100vw", height: "100vh", display: "block", touchAction: "none" }}
        onPointerDown={pointer.onPointerDown}
        onPointerMove={pointer.onPointerMove}
        onPointerUp={pointer.onPointerUp}
        onDoubleClick={pointer.onDoubleClick}
        onPointerLeave={pointer.onPointerLeave}
      />
      {!hasSelection && (
        <SelectionHintBar
          notice={notice}
          noticeError={noticeError}
          hintText={hintText}
          picking={colorSampler.picking}
          kind={kind}
          onKindChange={changeKind}
          pickerLabel={pickerLabel}
          onTogglePicker={togglePicker}
        />
      )}
      {hasSelection && (
        <SelectionBarsLayer
          topBar={selection && !recorded && !recordMode ? (
            <SelectionPanel shape={selection} monitor={monitor} onShapeKind={changeKind} onCornerRadius={setCornerRadius} onBoundsField={setBoundsField} />
          ) : null}
          toolbar={toolbar}
          selection={rectToCss(crop, uiScale)}
          viewport={viewport}
        />
      )}
      <CaptureOverlays
        label={t("screenshot.toolText")}
        editing={editing}
        color={color}
        uiScale={uiScale}
        inputRef={inputRef}
        onUpdateEditing={updateEditing}
        onCommitEditing={commitEditing}
        onCancelEditing={cancelEditing}
        ocrRequest={ocrRequest}
        onCloseOcr={() => setOcrRequest(null)}
        qrVisible={qr.visible}
        qrCodes={qr.codes}
        onCloseQr={qr.dismiss}
        picking={colorSampler.picking}
        sample={colorSampler.sample}
        colorFormat={colorFormat}
        shortcuts={shortcutOverrides}
        onCycleFormat={cycleColorFormat}
        onCopyColor={handleCopyColor}
      />
    </div>
  );
}
