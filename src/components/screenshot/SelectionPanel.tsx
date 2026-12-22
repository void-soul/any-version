import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ScreenshotMonitor } from "./api";
import { rectToCss, selectionPanelPlacement } from "./selectionGeometry";
import {
  MIN_SELECTION_SIZE,
  selectionBounds,
  type SelectionKind,
  type SelectionShape,
  type SizeField,
} from "./selectionShape";
import SelectionShapeButtons from "./SelectionShapeButtons";

interface SelectionPanelProps {
  shape: SelectionShape;
  monitor: ScreenshotMonitor;
  uiScale: number;
  viewport: { w: number; h: number };
  onShapeKind: (kind: SelectionKind) => void;
  onCornerRadius: (radius: number) => void;
  onBoundsField: (field: SizeField, value: number) => void;
}

const inputClass =
  "w-14 rounded-md border border-white/15 bg-black/30 px-1.5 py-0.5 text-right text-caption text-slate-100 outline-none focus:border-sky-400 disabled:opacity-40";

interface NumberFieldProps {
  label?: string;
  value: number;
  min: number;
  max: number;
  title: string;
  disabled?: boolean;
  onCommit: (value: number) => void;
}

function NumberField({
  label,
  value,
  min,
  max,
  title,
  disabled = false,
  onCommit,
}: NumberFieldProps) {
  const [focused, setFocused] = useState(false);
  const [draft, setDraft] = useState(() => String(value));
  const cancelRef = useRef(false);

  useEffect(() => {
    if (!focused) setDraft(String(value));
  }, [value, focused]);

  const commit = () => {
    const parsed = Number(draft);
    if (!Number.isFinite(parsed) || draft.trim() === "") {
      setDraft(String(value));
      return;
    }
    const clamped = Math.min(max, Math.max(min, Math.round(parsed)));
    setDraft(String(clamped));
    if (clamped !== value) onCommit(clamped);
  };

  return (
    <label className="flex w-full items-center justify-between gap-1 text-caption text-slate-300">
      {label && (
        <span className="select-none" title={title}>
          {label}
        </span>
      )}
      <input
        type="number"
        inputMode="numeric"
        className={inputClass}
        value={draft}
        min={min}
        max={max}
        disabled={disabled}
        title={title}
        aria-label={title}
        onChange={(event) => setDraft(event.target.value)}
        onFocus={(event) => {
          setFocused(true);
          event.currentTarget.select();
        }}
        onBlur={() => {
          setFocused(false);
          if (cancelRef.current) {
            cancelRef.current = false;
            setDraft(String(value));
            return;
          }
          commit();
        }}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") {
            event.preventDefault();
            event.currentTarget.blur();
          } else if (event.key === "Escape") {
            event.preventDefault();
            cancelRef.current = true;
            event.currentTarget.blur();
          }
        }}
      />
    </label>
  );
}

const DEFAULT_PANEL_SIZE = { width: 112, height: 280 };

/** 左侧竖向选区调整面板：形状、X/Y/宽/高与圆角；与底部标注栏同屏，随时调整选区。 */
export default function SelectionPanel({
  shape,
  monitor,
  uiScale,
  viewport,
  onShapeKind,
  onCornerRadius,
  onBoundsField,
}: SelectionPanelProps) {
  const { t } = useTranslation();
  const panelRef = useRef<HTMLDivElement | null>(null);
  const lastRadiusRef = useRef(Math.max(1, Math.round(8)));
  const [size, setSize] = useState(DEFAULT_PANEL_SIZE);

  useLayoutEffect(() => {
    const el = panelRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      const width = Math.round(rect.width);
      const height = Math.round(rect.height);
      if (width <= 0 || height <= 0) return;
      setSize((prev) =>
        prev.width === width && prev.height === height ? prev : { width, height },
      );
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const bounds = selectionBounds(shape);
  const x = Math.round(bounds.x);
  const y = Math.round(bounds.y);
  const width = Math.max(1, Math.round(bounds.width));
  const height = Math.max(1, Math.round(bounds.height));
  const cornerRadius = shape.kind === "ellipse" ? 0 : Math.round(shape.cornerRadius);
  const radiusEnabled = cornerRadius > 0;
  if (cornerRadius > 0) lastRadiusRef.current = cornerRadius;
  const maxRadius = Math.max(0, Math.floor(Math.min(width, height) / 2));
  const placement = selectionPanelPlacement(size, rectToCss(bounds, uiScale), viewport);

  const toggleRadius = () => {
    if (radiusEnabled) {
      lastRadiusRef.current = Math.max(1, cornerRadius);
      onCornerRadius(0);
      return;
    }
    onCornerRadius(Math.min(maxRadius, Math.max(1, lastRadiusRef.current)));
  };

  return (
    <div
      ref={panelRef}
      style={{
        position: "fixed",
        left: placement.left,
        top: placement.top,
        maxHeight: Math.max(120, viewport.h - 24),
        zIndex: 40,
        cursor: "default",
      }}
      className="flex w-[116px] flex-col gap-1.5 overflow-y-auto rounded-lg border border-sky-400/40 bg-slate-900/95 p-2 text-caption text-slate-100 shadow-2xl"
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <SelectionShapeButtons kind={shape.kind} onChange={onShapeKind} layout="grid" />
      <span className="h-px w-full bg-white/15" />
      <NumberField
        label={t("screenshot.selectionX")}
        value={x}
        min={0}
        max={Math.max(0, monitor.width - width)}
        title={`${t("screenshot.selectionX")} (px)`}
        onCommit={(value) => onBoundsField("x", value)}
      />
      <NumberField
        label={t("screenshot.selectionY")}
        value={y}
        min={0}
        max={Math.max(0, monitor.height - height)}
        title={`${t("screenshot.selectionY")} (px)`}
        onCommit={(value) => onBoundsField("y", value)}
      />
      <NumberField
        label={t("screenshot.selectionWidth")}
        value={width}
        min={MIN_SELECTION_SIZE}
        max={Math.max(1, monitor.width - x)}
        title={`${t("screenshot.selectionWidth")} (px)`}
        onCommit={(value) => onBoundsField("width", value)}
      />
      <NumberField
        label={t("screenshot.selectionHeight")}
        value={height}
        min={MIN_SELECTION_SIZE}
        max={Math.max(1, monitor.height - y)}
        title={`${t("screenshot.selectionHeight")} (px)`}
        onCommit={(value) => onBoundsField("height", value)}
      />
      {shape.kind !== "ellipse" && (
        <>
          <span className="h-px w-full bg-white/15" />
          <label
            className="flex w-full items-center gap-1 text-caption text-slate-300"
            title={t("screenshot.cornerRadius")}
          >
            <input
              type="checkbox"
              checked={radiusEnabled}
              onChange={toggleRadius}
              aria-label={t("screenshot.cornerRadius")}
              className="h-3.5 w-3.5 accent-sky-500 cursor-pointer"
            />
            <span className="select-none">{t("screenshot.cornerRadius")}</span>
          </label>
          <NumberField
            value={cornerRadius}
            min={0}
            max={maxRadius}
            title={`${t("screenshot.cornerRadius")} (px)`}
            disabled={!radiusEnabled}
            onCommit={(value) => {
              if (value > 0) lastRadiusRef.current = value;
              onCornerRadius(value);
            }}
          />
        </>
      )}
    </div>
  );
}
