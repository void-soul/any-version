import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Copy } from "lucide-react";
import { formatColor, parseHexColor, type ColorFormat } from "./colorFormat";
import {
  MAGNIFIER_CELL,
  MAGNIFIER_CENTER_COL,
  MAGNIFIER_CENTER_ROW,
  MAGNIFIER_COLS,
  MAGNIFIER_GRID_HEIGHT,
  MAGNIFIER_GRID_WIDTH,
  MAGNIFIER_ROWS,
  magnifierPlacement,
  type MagnifierSize,
} from "./colorMagnifier";
import type { ColorSample } from "./useColorSampler";
import { bindingFor, type ShortcutOverrides } from "./screenshotShortcuts";

interface ColorPickerPanelProps {
  sample: ColorSample | null;
  activeColor: string;
  format: ColorFormat;
  uiScale: number;
  origin?: { x: number; y: number };
  shortcuts?: ShortcutOverrides | null;
  onCycleFormat: () => void;
  onCopy: () => void;
}

/** 取色放大镜：跟随光标显示 11×9 像素网格、中心像素、物理坐标与当前格式色值。 */
export default function ColorPickerPanel({
  sample,
  activeColor,
  format,
  uiScale,
  origin = { x: 0, y: 0 },
  shortcuts,
  onCycleFormat,
  onCopy,
}: ColorPickerPanelProps) {
  const { t } = useTranslation();
  const panelRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [panelSize, setPanelSize] = useState<MagnifierSize>({ w: 176, h: 190 });
  const visible = sample !== null;

  useLayoutEffect(() => {
    if (!visible) return;
    const el = panelRef.current;
    if (!el) return;
    const measure = () => {
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      setPanelSize((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [visible]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || !sample) return;
    const image = ctx.createImageData(MAGNIFIER_COLS, MAGNIFIER_ROWS);
    for (let i = 0; i < image.data.length / 4 && i < sample.grid.length; i++) {
      const { r, g, b } = parseHexColor(sample.grid[i]);
      image.data[i * 4] = r;
      image.data[i * 4 + 1] = g;
      image.data[i * 4 + 2] = b;
      image.data[i * 4 + 3] = 255;
    }
    ctx.putImageData(image, 0, 0);
  }, [sample]);

  if (!sample) return null;
  const withHint = (label: string, id: "cycleColorFormat" | "copyColor") => {
    const key = bindingFor(shortcuts, id);
    return key ? `${label} (${key})` : label;
  };
  const color = sample.color || activeColor;
  const scale = Math.max(0.01, uiScale);
  const cursor = { x: origin.x + sample.point.x / scale, y: origin.y + sample.point.y / scale };
  const placement = magnifierPlacement(cursor, panelSize, {
    w: window.innerWidth,
    h: window.innerHeight,
  });
  return (
    <div
      ref={panelRef}
      className="fixed z-50 w-[176px] rounded-lg border border-white/15 bg-slate-900/95 p-1.5 text-slate-100 shadow-xl"
      style={{ left: placement.x, top: placement.y }}
    >
      <div
        className="relative mx-auto overflow-hidden rounded-sm border border-white/20"
        style={{ width: MAGNIFIER_GRID_WIDTH, height: MAGNIFIER_GRID_HEIGHT }}
      >
        <canvas
          ref={canvasRef}
          width={MAGNIFIER_COLS}
          height={MAGNIFIER_ROWS}
          className="block h-full w-full"
          style={{ imageRendering: "pixelated" }}
        />
        <div
          className="pointer-events-none absolute inset-0"
          style={{
            backgroundImage:
              "linear-gradient(to right, rgba(255,255,255,0.12) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.12) 1px, transparent 1px)",
            backgroundSize: `${MAGNIFIER_CELL}px ${MAGNIFIER_CELL}px`,
          }}
        />
        <div
          className="pointer-events-none absolute"
          style={{
            left: MAGNIFIER_CENTER_COL * MAGNIFIER_CELL,
            top: MAGNIFIER_CENTER_ROW * MAGNIFIER_CELL,
            width: MAGNIFIER_CELL,
            height: MAGNIFIER_CELL,
            boxShadow: "inset 0 0 0 1px rgba(255,255,255,0.95), 0 0 0 1px rgba(0,0,0,0.55)",
          }}
        />
      </div>
      <div className="mt-1 flex items-center gap-1.5">
        <span
          className="h-[18px] w-[18px] shrink-0 rounded border border-white/30"
          style={{ background: color }}
        />
        <span className="min-w-0 flex-1 break-all font-mono text-[11px] leading-tight">
          {formatColor(color, format)}
        </span>
      </div>
      <div className="mt-1 flex items-center gap-1 text-[10px] leading-none text-slate-400">
        <span className="min-w-0 flex-1 truncate font-mono">
          X {sample.point.x} Y {sample.point.y}
        </span>
        <button
          type="button"
          title={withHint(t("screenshot.colorFormat"), "cycleColorFormat")}
          aria-label={t("screenshot.colorFormat")}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onCycleFormat}
          className="rounded bg-white/10 px-1 py-0.5 text-[10px] text-slate-200 hover:bg-white/20 cursor-pointer"
        >
          {format.toUpperCase()}
        </button>
        <button
          type="button"
          title={withHint(t("screenshot.copyColorValue"), "copyColor")}
          aria-label={t("screenshot.copyColorValue")}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onCopy}
          className="flex h-4 w-4 items-center justify-center rounded text-slate-300 hover:bg-white/10 cursor-pointer"
        >
          <Copy className="w-3 h-3" />
        </button>
      </div>
      <div className="mt-1 text-[10px] leading-[13px] text-slate-400">
        {t("screenshot.colorPickHint")}
      </div>
    </div>
  );
}
