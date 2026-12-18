import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  numberArrowTarget,
  redo,
  renumberAll,
  stepNumber,
  toggleNumberArrowAt,
  undo,
  type Rect,
  type ToolKind,
} from "./annotationModel";
import AnnotationInput from "./AnnotationInput";
import ColorPickerPanel from "./ColorPickerPanel";
import { setArrowStyle } from "./arrowModel";
import { formatColor } from "./colorFormat";
import {
  cancelScreenshot,
  onRecordingFailed,
  onRecordingReady,
  startRecording,
  type RecordingReadyEvent,
  type ScreenshotMonitor,
} from "./api";
import { renderSelectionPng, renderVideoOverlay } from "./exportImage";
import LongShotFrame from "./LongShotFrame";
import LongShotPreview from "./LongShotPreview";
import OcrPanel from "./OcrPanel";
import { clientToPhysical } from "./render";
import ScreenshotToolbar from "./ScreenshotToolbar";
import { toolbarPlacement } from "./selectionGeometry";
import { useAnnotateEditor } from "./useAnnotateEditor";
import { useAnnotateHotkeys } from "./useAnnotateHotkeys";
import { useColorSampler } from "./useColorSampler";
import { useImageActions } from "./useImageActions";
import { useLongShot } from "./useLongShot";
import { useRecordedPlayback } from "./useRecordedPlayback";
import { useScreenshotShortcutOverrides } from "./useScreenshotShortcuts";

interface AnnotateViewProps {
  monitor: ScreenshotMonitor;
  bg: ImageBitmap;
  crop: Rect;
  uiScale: number;
}

const quietClose = () => {
  void cancelScreenshot().catch((err) => console.warn("[screenshot] 关闭浮层失败", err));
};

/** 标注阶段：在选区内绘制、选中/移动标注、编辑文字与编号，并执行复制/保存/贴图/OCR/长截图/录制。 */
export default function AnnotateView({ monitor, bg, crop, uiScale }: AnnotateViewProps) {
  const { t } = useTranslation();
  const [recordMode, setRecordMode] = useState(false);
  const [recordFormat, setRecordFormat] = useState<"mp4" | "gif">("mp4");
  const [recording, setRecording] = useState(false);
  const [recorded, setRecorded] = useState<RecordingReadyEvent | null>(null);
  const [ocrRequest, setOcrRequest] = useState<{ png: string; autoTranslate: boolean } | null>(null);
  const [viewport, setViewport] = useState({ w: window.innerWidth, h: window.innerHeight });
  const playback = useRecordedPlayback(recorded, monitor, crop, bg);
  const effectiveBg = playback.liveBg ?? bg;
  const {
    canvasRef,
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
    editing,
    editingRef,
    updateEditing,
    cancelEditing,
    commitEditing,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handleDoubleClick,
    removeSelected,
  } = useAnnotateEditor({
    bg: effectiveBg,
    crop,
    uiScale,
    disabled: recordMode || recording,
    bgRevision: playback.revision,
  });

  const pinRect = {
    x: monitor.x + Math.round(crop.x),
    y: monitor.y + Math.round(crop.y),
    width: Math.max(1, Math.round(crop.width)),
    height: Math.max(1, Math.round(crop.height)),
  };
  const actions = useImageActions(() => {
    if (recorded) {
      const overlay = renderVideoOverlay(
        recorded.width,
        recorded.height,
        crop,
        history.annotations,
        bg,
      );
      return { pngBase64: overlay.pngBase64, video: { mosaics: overlay.mosaics } };
    }
    return renderSelectionPng(bg, crop, history.annotations);
  }, pinRect);
  const { setStatus } = actions;
  const longShot = useLongShot(monitor, crop);
  const colorSampler = useColorSampler(effectiveBg, applyPickedColor);
  const shortcutOverrides = useScreenshotShortcutOverrides();

  useEffect(() => {
    const onResize = () => setViewport({ w: window.innerWidth, h: window.innerHeight });
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    let disposed = false;
    let offReady: (() => void) | null = null;
    let offFailed: (() => void) | null = null;
    void onRecordingReady((payload) => {
      if (disposed) return;
      setRecording(false);
      setRecordMode(false);
      setRecorded(payload);
      setStatus(
        payload.limitReached
          ? t("screenshot.recordingLimitReached")
          : t("screenshot.recordingEditHint"),
      );
    })
      .then((off) => {
        if (disposed) off();
        else offReady = off;
      })
      .catch((err) => console.warn("[screenshot] 监听录像就绪事件失败", err));
    void onRecordingFailed((message) => {
      if (disposed) return;
      setRecording(false);
      setRecordMode(false);
      setRecorded(null);
      setStatus(message || t("screenshot.recordingFailed"));
    })
      .then((off) => {
        if (disposed) off();
        else offFailed = off;
      })
      .catch((err) => console.warn("[screenshot] 监听录像失败事件失败", err));
    return () => {
      disposed = true;
      offReady?.();
      offFailed?.();
    };
  }, [setStatus, t]);

  const handleOcr = (autoTranslate: boolean) => {
    try {
      setOcrRequest({ png: renderSelectionPng(bg, crop, history.annotations), autoTranslate });
    } catch (err) {
      actions.setStatus(String(err));
    }
  };

  const handleLongShot = () => {
    commitEditing();
    longShot.start();
  };

  const handleRecord = () => {
    commitEditing();
    setRecording(true);
    setRecordMode(false);
    void startRecording({
      monitor: monitor.index,
      x: Math.max(0, Math.round(crop.x)),
      y: Math.max(0, Math.round(crop.y)),
      width: Math.max(1, Math.round(crop.width)),
      height: Math.max(1, Math.round(crop.height)),
      format: recordFormat,
    }).catch((err) => {
      setRecording(false);
      actions.setStatus(String(err));
    });
  };

  const pointFromEvent = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    return canvas ? clientToPhysical(event, canvas) : { x: 0, y: 0 };
  };

  const handleToolChange = (next: ToolKind) => {
    colorSampler.stopPicking();
    setTool(next);
  };

  const handleColorChange = (next: string) => {
    colorSampler.stopPicking();
    setColor(next);
  };

  const handleCopyColor = () => {
    const value = formatColor(colorSampler.sample?.color ?? color, colorFormat);
    void navigator.clipboard
      .writeText(value)
      .then(() => actions.setStatus(t("screenshot.colorValueCopied", { value })))
      .catch((err) => actions.setStatus(String(err)));
  };

  useAnnotateHotkeys({
    editing: editing !== null,
    ocrOpen: ocrRequest !== null,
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
    onQuit: quietClose,
    onExitRecordMode: () => setRecordMode(false),
    onToggleRecordMode: () => setRecordMode((value) => !value),
    onUndo: () => setHistory(undo),
    onRedo: () => setHistory(redo),
    onCopy: () => void actions.copy(),
    onSave: () => void actions.save(),
    onDeleteSelected: removeSelected,
    onToolChange: handleToolChange,
    onTogglePicker: colorSampler.togglePicking,
    onCycleColorFormat: cycleColorFormat,
    onCopyColor: handleCopyColor,
    onNudgeColor: colorSampler.nudgeSample,
    onLongShot: () => {
      if (!actions.busy) handleLongShot();
    },
    onOcr: () => {
      if (!actions.busy) handleOcr(false);
    },
    onTranslate: () => {
      if (!actions.busy) handleOcr(true);
    },
    onPin: () => void actions.pin(),
  });

  const selectedAnn = history.annotations.find((item) => item.id === selectedId) ?? null;
  const selectedNumberAnn = selectedAnn && selectedAnn.kind === "number" ? selectedAnn : null;
  const selectedNumber = selectedNumberAnn ? selectedNumberAnn.number ?? null : null;
  const numberHasArrow = selectedNumberAnn ? numberArrowTarget(selectedNumberAnn) !== null : false;
  const hasNumbers = history.annotations.some((item) => item.kind === "number");
  const selectedArrow = selectedAnn && selectedAnn.kind === "arrow" ? selectedAnn : null;

  const handleArrowDashedChange = (dashed: boolean) => {
    setArrowDashed(dashed);
    if (selectedArrow) setHistory((h) => setArrowStyle(h, selectedArrow.id, { dashed }));
  };

  const handleArrowCurvedChange = (curved: boolean) => {
    setArrowCurved(curved);
    if (selectedArrow) setHistory((h) => setArrowStyle(h, selectedArrow.id, { curved }));
  };

  const toolbarStyle = toolbarPlacement(crop, uiScale, viewport);

  const onCanvasPointerDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (colorSampler.picking) {
      event.preventDefault();
      if (event.button === 0) colorSampler.pickAt(pointFromEvent(event));
      return;
    }
    handlePointerDown(event);
  };

  const onCanvasPointerMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (colorSampler.picking) {
      colorSampler.moveSample(pointFromEvent(event));
      return;
    }
    handlePointerMove(event);
  };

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
    return <LongShotFrame crop={crop} uiScale={uiScale} />;
  }

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "#000",
        cursor: colorSampler.picking || (tool !== "select" && !recordMode) ? "crosshair" : "default",
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        if (ocrRequest) {
          setOcrRequest(null);
          return;
        }
        if (colorSampler.picking) {
          colorSampler.stopPicking();
          return;
        }
        if (editingRef.current) cancelEditing();
        else if (recordMode) setRecordMode(false);
        else quietClose();
      }}
    >
      <canvas
        ref={canvasRef}
        width={monitor.width}
        height={monitor.height}
        style={{ width: "100vw", height: "100vh", display: "block", touchAction: "none" }}
        onPointerDown={onCanvasPointerDown}
        onPointerMove={onCanvasPointerMove}
        onPointerUp={(event) => {
          if (!colorSampler.picking) handlePointerUp(event);
        }}
        onPointerLeave={() => {
          if (colorSampler.picking) colorSampler.clearSample();
        }}
        onDoubleClick={(event) => {
          if (!colorSampler.picking) handleDoubleClick(event);
        }}
      />
      {editing && (
        <AnnotationInput
          editing={editing}
          color={color}
          uiScale={uiScale}
          inputRef={inputRef}
          label={t("screenshot.toolText")}
          onChange={(value) => updateEditing({ ...editing, value })}
          onCommit={commitEditing}
          onCancel={cancelEditing}
        />
      )}
      <ScreenshotToolbar
        style={toolbarStyle}
        shortcuts={shortcutOverrides}
        tool={tool}
        onToolChange={handleToolChange}
        color={color}
        onColorChange={handleColorChange}
        colorFormat={colorFormat}
        onCycleColorFormat={cycleColorFormat}
        picking={colorSampler.picking}
        onTogglePicker={colorSampler.togglePicking}
        strokeWidth={strokeWidth}
        onStrokeWidthChange={setStrokeWidth}
        arrowStyleVisible={tool === "arrow" || Boolean(selectedArrow)}
        arrowDashed={selectedArrow ? Boolean(selectedArrow.dashed) : arrowDashed}
        arrowCurved={selectedArrow ? Boolean(selectedArrow.curved) : arrowCurved}
        onArrowDashedChange={handleArrowDashedChange}
        onArrowCurvedChange={handleArrowCurvedChange}
        canUndo={history.past.length > 0}
        canRedo={history.future.length > 0}
        onUndo={() => setHistory(undo)}
        onRedo={() => setHistory(redo)}
        selectedNumber={selectedNumber}
        numberHasArrow={numberHasArrow}
        hasNumbers={hasNumbers}
        onStepNumber={(delta) => {
          if (selectedNumberAnn) setHistory((h) => stepNumber(h, selectedNumberAnn.id, delta));
        }}
        onToggleNumberArrow={() => {
          if (selectedNumberAnn) setHistory((h) => toggleNumberArrowAt(h, selectedNumberAnn.id, crop));
        }}
        onRenumber={() => setHistory(renumberAll)}
        recordFormat={recordFormat}
        onRecordFormatChange={setRecordFormat}
        recordMode={recordMode}
        recorded={Boolean(recorded)}
        progress={actions.progress}
        onEnterRecordMode={() => setRecordMode(true)}
        onExitRecordMode={() => setRecordMode(false)}
        onStartRecord={handleRecord}
        onOcr={() => handleOcr(false)}
        onTranslate={() => handleOcr(true)}
        onLongShot={handleLongShot}
        busy={actions.busy}
        status={actions.status || playback.error || longShot.error}
        onCopy={() => void actions.copy()}
        onCopyFile={() => void actions.copyFile()}
        onSave={() => void actions.save()}
        onSaveAs={() => void actions.saveAs()}
        onPin={() => void actions.pin()}
        onCancel={quietClose}
      />
      {ocrRequest && (
        <OcrPanel
          pngBase64={ocrRequest.png}
          autoTranslate={ocrRequest.autoTranslate}
          onClose={() => setOcrRequest(null)}
        />
      )}
      {colorSampler.picking && (
        <ColorPickerPanel
          sample={colorSampler.sample}
          activeColor={color}
          format={colorFormat}
          uiScale={uiScale}
          shortcuts={shortcutOverrides}
          onCycleFormat={cycleColorFormat}
          onCopy={handleCopyColor}
        />
      )}
    </div>
  );
}
