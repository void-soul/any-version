import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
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
import { copyImageToClipboard, getPinBlob, saveImageToFile, updatePin } from "./api";
import { renderSelectionPng } from "./exportImage";
import { clientToPhysical } from "./render";
import ScreenshotToolbar from "./ScreenshotToolbar";
import { useAnnotateEditor } from "./useAnnotateEditor";
import { useAnnotateHotkeys } from "./useAnnotateHotkeys";
import { useColorSampler } from "./useColorSampler";
import { useScreenshotShortcutOverrides } from "./useScreenshotShortcuts";

function closeEditWindow() {
  void getCurrentWindow()
    .close()
    .catch((err) => console.error("[screenshot] 关闭贴图编辑窗口失败", err));
}

interface PinEditEditorProps {
  id: number;
  bg: ImageBitmap;
}

/** 贴图编辑画布：复用标注状态/手势，工具栏提供复制、保存、更新原贴图与关闭。 */
function PinEditEditor({ id, bg }: PinEditEditorProps) {
  const { t } = useTranslation();
  const crop = useMemo<Rect>(() => ({ x: 0, y: 0, width: bg.width, height: bg.height }), [bg]);
  const [uiScale, setUiScale] = useState(1);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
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
    updateEditing,
    cancelEditing,
    commitEditing,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handleDoubleClick,
    removeSelected,
  } = useAnnotateEditor({ bg, crop, uiScale });
  const colorSampler = useColorSampler(bg, applyPickedColor);
  const shortcutOverrides = useScreenshotShortcutOverrides();

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const measure = () => {
      const rect = canvas.getBoundingClientRect();
      if (rect.width > 0) {
        const ratio = canvas.width / rect.width;
        if (ratio > 0 && Number.isFinite(ratio)) setUiScale(ratio);
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(canvas);
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [bg, canvasRef]);

  const exportPng = () => renderSelectionPng(bg, crop, history.annotations);

  const handleCopy = async () => {
    if (busy) return;
    commitEditing();
    setBusy(true);
    setStatus("");
    try {
      await copyImageToClipboard(exportPng());
      setStatus(t("screenshot.copied"));
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCopyFile = async () => {
    if (busy) return;
    commitEditing();
    setBusy(true);
    setStatus("");
    try {
      await copyImageToClipboard(exportPng(), null, "file");
      setStatus(t("screenshot.copiedFile"));
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSave = async () => {
    if (busy) return;
    commitEditing();
    setBusy(true);
    setStatus("");
    try {
      const path = await saveImageToFile(exportPng());
      setStatus(t("screenshot.savedTo", { path }));
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleApply = async () => {
    if (busy) return;
    commitEditing();
    setBusy(true);
    setStatus("");
    try {
      await updatePin(id, exportPng());
      setStatus(t("screenshot.pinUpdated"));
      closeEditWindow();
    } catch (err) {
      setStatus(String(err));
      setBusy(false);
    }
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
      .then(() => setStatus(t("screenshot.colorValueCopied", { value })))
      .catch((err) => setStatus(String(err)));
  };

  useAnnotateHotkeys({
    editing: editing !== null,
    ocrOpen: false,
    preview: false,
    recordMode: false,
    captureMode: false,
    pickerActive: colorSampler.picking,
    selectedId,
    shortcutOverrides,
    onCancelEdit: cancelEditing,
    onExitPicker: colorSampler.stopPicking,
    onCloseOcr: () => undefined,
    onQuit: closeEditWindow,
    onExitRecordMode: () => undefined,
    onUndo: () => setHistory(undo),
    onRedo: () => setHistory(redo),
    onCopy: () => void handleCopy(),
    onSave: () => void handleSave(),
    onDeleteSelected: removeSelected,
    onToolChange: handleToolChange,
    onTogglePicker: colorSampler.togglePicking,
    onCycleColorFormat: cycleColorFormat,
    onCopyColor: handleCopyColor,
    onNudgeColor: colorSampler.nudgeSample,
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
  const canvasRect = canvasRef.current?.getBoundingClientRect();
  const inputOrigin = canvasRect ? { x: canvasRect.left, y: canvasRect.top } : { x: 0, y: 0 };

  return (
    <div
      className="w-screen h-screen flex flex-col bg-slate-950 text-slate-200 overflow-hidden"
      onContextMenu={(event) => {
        event.preventDefault();
        if (colorSampler.picking) colorSampler.stopPicking();
      }}
    >
      <div className="flex w-full justify-center overflow-x-auto px-2 pt-2">
        <ScreenshotToolbar
          mode="edit"
          style={{ position: "static" }}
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
          busy={busy}
          status={status}
          onCopy={() => void handleCopy()}
          onCopyFile={() => void handleCopyFile()}
          onSave={() => void handleSave()}
          onCancel={closeEditWindow}
          applyLabel={t("screenshot.pinEditUpdate")}
          onApply={() => void handleApply()}
        />
      </div>
      <div className="relative flex-1 min-h-0 flex items-center justify-center p-3">
        <canvas
          ref={canvasRef}
          width={bg.width}
          height={bg.height}
          style={{
            maxWidth: "100%",
            maxHeight: "100%",
            width: "auto",
            height: "auto",
            display: "block",
            touchAction: "none",
            cursor: colorSampler.picking || tool !== "select" ? "crosshair" : "default",
          }}
          onPointerDown={(event) => {
            if (colorSampler.picking) {
              event.preventDefault();
              if (event.button === 0) colorSampler.pickAt(pointFromEvent(event));
              return;
            }
            handlePointerDown(event);
          }}
          onPointerMove={(event) => {
            if (colorSampler.picking) {
              colorSampler.moveSample(pointFromEvent(event));
              return;
            }
            handlePointerMove(event);
          }}
          onPointerLeave={() => {
            if (colorSampler.picking) colorSampler.clearSample();
          }}
          onPointerUp={(event) => {
            if (!colorSampler.picking) handlePointerUp(event);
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
            origin={inputOrigin}
            label={t("screenshot.toolText")}
            onChange={(value) => updateEditing({ ...editing, value })}
            onCommit={commitEditing}
            onCancel={cancelEditing}
          />
        )}
        {colorSampler.picking && (
          <ColorPickerPanel
            sample={colorSampler.sample}
            activeColor={color}
            format={colorFormat}
            uiScale={uiScale}
            origin={inputOrigin}
            shortcuts={shortcutOverrides}
            onCycleFormat={cycleColorFormat}
            onCopy={handleCopyColor}
          />
        )}
      </div>
    </div>
  );
}

/** 贴图编辑窗口入口：读取贴图 PNG（可按反转状态烘焙底色）后进入标注编辑。 */
export default function PinEditWindow() {
  const { t } = useTranslation();
  const params = new URLSearchParams(window.location.search);
  const id = Number(params.get("id") ?? "0");
  const invert = params.get("invert") === "1";
  const [bg, setBg] = useState<ImageBitmap | null>(null);
  const [error, setError] = useState("");
  const bgRef = useRef<ImageBitmap | null>(null);

  useEffect(() => {
    let disposed = false;
    (async () => {
      try {
        const blob = await getPinBlob(id);
        if (disposed) return;
        let bitmap = await createImageBitmap(blob);
        if (disposed) {
          bitmap.close();
          return;
        }
        if (invert) {
          const canvas = document.createElement("canvas");
          canvas.width = bitmap.width;
          canvas.height = bitmap.height;
          const ctx = canvas.getContext("2d");
          if (ctx) {
            ctx.filter = "invert(1)";
            ctx.drawImage(bitmap, 0, 0);
            const inverted = await createImageBitmap(canvas);
            bitmap.close();
            bitmap = inverted;
          }
        }
        if (disposed) {
          bitmap.close();
          return;
        }
        bgRef.current = bitmap;
        setBg(bitmap);
      } catch (err) {
        if (!disposed) setError(String(err));
      }
    })();
    return () => {
      disposed = true;
      bgRef.current?.close();
      bgRef.current = null;
    };
  }, [id, invert]);

  return (
    <div className="w-screen h-screen bg-slate-950 text-slate-200">
      {error ? (
        <div className="w-screen h-screen flex items-center justify-center p-6">
          <div className="space-y-3 rounded-lg border border-red-400/30 bg-slate-900/95 px-4 py-3 text-caption">
            <p className="break-words text-red-300">{error}</p>
            <button
              type="button"
              onClick={closeEditWindow}
              className="rounded-md bg-sky-500 px-3 py-1 text-white cursor-pointer"
            >
              {t("screenshot.close")}
            </button>
          </div>
        </div>
      ) : bg ? (
        <PinEditEditor id={id} bg={bg} />
      ) : (
        <div className="w-screen h-screen flex items-center justify-center text-caption text-slate-400">
          {t("screenshot.loading")}
        </div>
      )}
    </div>
  );
}
