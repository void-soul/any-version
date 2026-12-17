import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Pipette } from "lucide-react";
import type { Point, Rect } from "./annotationModel";
import type { ScreenshotMonitor, ScreenshotSessionInfo } from "./api";
import { drawSelectScene, drawSizeLabel, clientToPhysical, ACCENT } from "./render";
import ColorPickerPanel from "./ColorPickerPanel";
import { cycleColorFormat, formatColor, type ColorFormat } from "./colorFormat";
import {
  localWindowRects,
  pickWindowAt,
  rectFromPoints,
  type LocalWindow,
} from "./selectionGeometry";
import { useColorSampler } from "./useColorSampler";
import {
  DEFAULT_SHORTCUT_CONTEXT,
  bindingFor,
  resolveShortcut,
  type ShortcutOverrides,
} from "./screenshotShortcuts";
import { useScreenshotShortcutOverrides } from "./useScreenshotShortcuts";

interface SelectViewProps {
  monitor: ScreenshotMonitor;
  bg: ImageBitmap;
  info: ScreenshotSessionInfo;
  onConfirm: (crop: Rect) => void;
  onCancel: () => void;
}

interface SelectKeyHandlers {
  picking: boolean;
  stopPicking: () => void;
  togglePicker: () => void;
  cycleFormat: () => void;
  copyCurrentColor: () => void;
  nudgeSample: (dx: number, dy: number, step: number) => void;
  onCancel: () => void;
}

/** 选择阶段：冻结帧上拖动框选，或移动光标高亮窗口后单击吸附。 */
export default function SelectView({ monitor, bg, info, onConfirm, onCancel }: SelectViewProps) {
  const { t } = useTranslation();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [selection, setSelection] = useState<Rect | null>(null);
  const [hovered, setHovered] = useState<LocalWindow | null>(null);
  const [notice, setNotice] = useState("");
  const [noticeError, setNoticeError] = useState(false);
  const [uiScale, setUiScale] = useState(() => window.devicePixelRatio || 1);
  const [colorFormat, setColorFormat] = useState<ColorFormat>("hex");
  const [lastColor, setLastColor] = useState<string | null>(null);
  const shortcutOverrides = useScreenshotShortcutOverrides();
  const overridesRef = useRef<ShortcutOverrides>(shortcutOverrides);
  overridesRef.current = shortcutOverrides;
  const dragStart = useRef<Point | null>(null);
  const moved = useRef(false);
  const windows = useMemo(() => localWindowRects(info.windows, monitor), [info.windows, monitor]);

  const copyColorValue = (hex: string) => {
    const value = formatColor(hex, colorFormat);
    void navigator.clipboard
      .writeText(value)
      .then(() => {
        setNoticeError(false);
        setNotice(t("screenshot.colorValueCopied", { value }));
      })
      .catch((err) => {
        setNoticeError(true);
        setNotice(String(err));
      });
  };

  const sampler = useColorSampler(bg, (hex) => {
    setLastColor(hex);
    copyColorValue(hex);
  });

  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas && canvas.clientWidth > 0) {
      const ratio = canvas.width / canvas.clientWidth;
      if (ratio > 0 && Math.abs(ratio - uiScale) > 0.01) setUiScale(ratio);
    }
  }, [monitor.width, uiScale]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    drawSelectScene(ctx, {
      width: canvas.width,
      height: canvas.height,
      bg,
      selection,
      hovered,
      scale: uiScale,
    });
    if (selection && selection.width > 0 && selection.height > 0) {
      drawSizeLabel(ctx, selection, canvas.width, canvas.height, uiScale);
    }
  }, [bg, selection, hovered, uiScale, monitor.width, monitor.height]);

  const togglePicker = () => {
    setNotice("");
    setNoticeError(false);
    dragStart.current = null;
    setSelection(null);
    setHovered(null);
    if (sampler.picking) sampler.stopPicking();
    else sampler.togglePicking();
  };

  const pickerKey = bindingFor(shortcutOverrides, "togglePicker");
  const pickerLabel = pickerKey
    ? `${t("screenshot.toolPick")} (${pickerKey})`
    : t("screenshot.toolPick");

  const cycleFormat = () => setColorFormat((current) => cycleColorFormat(current));

  const copyCurrentColor = () => {
    const hex = sampler.sample?.color ?? lastColor;
    if (!hex) return;
    copyColorValue(hex);
  };

  const keyHandlers = useRef<SelectKeyHandlers>({
    picking: false,
    stopPicking: () => undefined,
    togglePicker: () => undefined,
    cycleFormat: () => undefined,
    copyCurrentColor: () => undefined,
    nudgeSample: () => undefined,
    onCancel,
  });
  keyHandlers.current = {
    picking: sampler.picking,
    stopPicking: sampler.stopPicking,
    togglePicker,
    cycleFormat,
    copyCurrentColor,
    nudgeSample: sampler.nudgeSample,
    onCancel,
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const handlers = keyHandlers.current;
      const action = resolveShortcut(
        event,
        {
          ...DEFAULT_SHORTCUT_CONTEXT,
          captureMode: true,
          pickerActive: handlers.picking,
          selectedId: null,
        },
        overridesRef.current,
      );
      if (!action) return;
      switch (action.kind) {
        case "escape":
          event.preventDefault();
          if (handlers.picking) handlers.stopPicking();
          else handlers.onCancel();
          break;
        case "togglePicker":
          event.preventDefault();
          handlers.togglePicker();
          break;
        case "cycleColorFormat":
          event.preventDefault();
          handlers.cycleFormat();
          break;
        case "copyColor":
          event.preventDefault();
          handlers.copyCurrentColor();
          break;
        case "nudgeColor":
          event.preventDefault();
          handlers.nudgeSample(action.dx, action.dy, action.step);
          break;
        default:
          break;
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const toPoint = (event: React.PointerEvent<HTMLCanvasElement>): Point => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    return clientToPhysical(event, canvas);
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (sampler.picking) {
      event.preventDefault();
      if (event.button === 0) sampler.pickAt(toPoint(event));
      return;
    }
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const p = toPoint(event);
    const hit = pickWindowAt(windows, p);
    dragStart.current = p;
    moved.current = false;
    setNotice("");
    setNoticeError(false);
    setHovered(hit);
    setSelection(null);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (sampler.picking) {
      sampler.moveSample(toPoint(event));
      return;
    }
    const p = toPoint(event);
    if (!dragStart.current) {
      setHovered(pickWindowAt(windows, p));
      return;
    }
    const start = dragStart.current;
    if (!moved.current && Math.hypot(p.x - start.x, p.y - start.y) > 4 * uiScale) {
      moved.current = true;
    }
    if (moved.current) {
      setSelection(rectFromPoints(start, p, monitor.width, monitor.height));
    }
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (sampler.picking) return;
    if (event.button !== 0) return;
    const start = dragStart.current;
    dragStart.current = null;
    if (!start) return;
    const p = toPoint(event);
    if (moved.current) {
      const rect = rectFromPoints(start, p, monitor.width, monitor.height);
      if (rect.width < 4 || rect.height < 4) {
        setSelection(null);
        setNoticeError(true);
        setNotice(t("screenshot.selectionTooSmall"));
        return;
      }
      setSelection(rect);
      onConfirm({
        x: Math.round(rect.x),
        y: Math.round(rect.y),
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      });
      return;
    }
    const hit = pickWindowAt(windows, p);
    if (!hit) {
      setNoticeError(false);
      setNotice(t("screenshot.selectionHint"));
      return;
    }
    setSelection(hit.rect);
    onConfirm({
      x: Math.round(hit.rect.x),
      y: Math.round(hit.rect.y),
      width: Math.round(hit.rect.width),
      height: Math.round(hit.rect.height),
    });
  };

  return (
    <div style={{ position: "fixed", inset: 0, cursor: "crosshair", background: "#000" }}>
      <canvas
        ref={canvasRef}
        width={monitor.width}
        height={monitor.height}
        style={{ width: "100vw", height: "100vh", display: "block", touchAction: "none" }}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerLeave={() => {
          if (sampler.picking) sampler.clearSample();
        }}
        onContextMenu={(event) => {
          event.preventDefault();
          if (sampler.picking) {
            sampler.stopPicking();
            return;
          }
          onCancel();
        }}
      />
      <div
        style={{
          position: "fixed",
          left: "50%",
          top: 18,
          transform: "translateX(-50%)",
          display: "flex",
          alignItems: "center",
          gap: 8,
          padding: "6px 12px",
          borderRadius: 8,
          background: "rgba(15, 23, 42, 0.86)",
          color: noticeError ? "#fecaca" : "#e2e8f0",
          fontSize: 13,
          border: `1px solid ${ACCENT}`,
          pointerEvents: "none",
          userSelect: "none",
          whiteSpace: "nowrap",
        }}
      >
        <span>
          {notice ||
            (sampler.picking ? t("screenshot.colorPickHint") : t("screenshot.selectHint"))}
        </span>
        <button
          type="button"
          title={pickerLabel}
          aria-label={t("screenshot.toolPick")}
          aria-pressed={sampler.picking}
          onMouseDown={(event) => event.preventDefault()}
          onClick={togglePicker}
          style={{
            pointerEvents: "auto",
            display: "flex",
            alignItems: "center",
            gap: 4,
            padding: "2px 8px",
            borderRadius: 6,
            fontSize: 12,
            cursor: "pointer",
            color: sampler.picking ? "#ffffff" : "#e2e8f0",
            background: sampler.picking ? "#0ea5e9" : "rgba(255,255,255,0.1)",
          }}
        >
          <Pipette className="w-3.5 h-3.5" />
          {pickerLabel}
        </button>
      </div>
      {sampler.picking && (
        <ColorPickerPanel
          sample={sampler.sample}
          activeColor={lastColor ?? "#000000"}
          format={colorFormat}
          uiScale={uiScale}
          shortcuts={shortcutOverrides}
          onCycleFormat={cycleFormat}
          onCopy={copyCurrentColor}
        />
      )}
    </div>
  );
}
