import { useTranslation } from "react-i18next";
import { ArrowUpRight, Minus, Pipette, Plus, RotateCcw } from "lucide-react";
import type { ToolKind } from "./annotationModel";
import { formatColor, type ColorFormat } from "./colorFormat";
import { bindingFor, type ShortcutOverrides } from "./screenshotShortcuts";

const COLORS = ["#ef4444", "#f97316", "#eab308", "#22c55e", "#3b82f6", "#a855f7", "#ffffff", "#111827"];
const WIDTHS = [2, 4, 6];

export interface ToolOptionsBarProps {
  shortcuts?: ShortcutOverrides | null;
  tool: ToolKind;
  color: string;
  onColorChange: (color: string) => void;
  colorFormat: ColorFormat;
  onCycleColorFormat: () => void;
  picking: boolean;
  onTogglePicker: () => void;
  strokeWidth: number;
  onStrokeWidthChange: (width: number) => void;
  arrowStyleVisible: boolean;
  arrowDashed: boolean;
  arrowCurved: boolean;
  onArrowDashedChange: (dashed: boolean) => void;
  onArrowCurvedChange: (curved: boolean) => void;
  selectedNumber: number | null;
  numberHasArrow: boolean;
  hasNumbers: boolean;
  busy: boolean;
  onStepNumber: (delta: number) => void;
  onToggleNumberArrow: () => void;
  onRenumber: () => void;
}

const chip =
  "flex h-6 w-6 items-center justify-center rounded-md cursor-pointer transition disabled:opacity-30 disabled:cursor-default";

/** 上下文参数条：只在绘图工具激活或选中编号时出现，避免主工具条堆满不相关按钮。 */
export default function ToolOptionsBar(props: ToolOptionsBarProps) {
  const { t } = useTranslation();
  const {
    shortcuts,
    tool, color, onColorChange, colorFormat, onCycleColorFormat, picking, onTogglePicker,
    strokeWidth, onStrokeWidthChange,
    arrowStyleVisible, arrowDashed, arrowCurved, onArrowDashedChange, onArrowCurvedChange,
    selectedNumber, numberHasArrow, hasNumbers, busy,
    onStepNumber, onToggleNumberArrow, onRenumber,
  } = props;

  const drawing = tool !== "select";
  const showColors = drawing || picking;
  const showSizes = drawing && tool !== "text" && tool !== "number";
  const showArrow = arrowStyleVisible;
  const showNumber = selectedNumber !== null;
  if (!showColors && !showNumber && !showArrow) return null;
  const withHint = (label: string, id: "togglePicker" | "cycleColorFormat") => {
    const key = bindingFor(shortcuts, id);
    return key ? `${label} (${key})` : label;
  };

  return (
    <div className="flex flex-wrap items-center gap-1 rounded-lg border border-white/10 bg-slate-900/95 px-2 py-1 shadow-xl text-slate-200">
      {showColors && (
        <>
          {COLORS.map((c) => (
            <button
              key={c}
              type="button"
              title={c}
              aria-label={c}
              aria-pressed={color === c}
              disabled={busy}
              onClick={() => onColorChange(c)}
              className={`w-4 h-4 rounded-full cursor-pointer border ${
                color === c ? "border-white ring-2 ring-sky-400" : "border-white/30"
              }`}
              style={{ background: c }}
            />
          ))}
          <button
            type="button"
            title={withHint(t("screenshot.toolPick"), "togglePicker")}
            aria-label={t("screenshot.toolPick")}
            aria-pressed={picking}
            disabled={busy}
            onClick={onTogglePicker}
            className={`${chip} ${picking ? "bg-sky-500 text-white" : "text-slate-200 hover:bg-white/10"}`}
          >
            <Pipette className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            title={withHint(t("screenshot.colorFormat"), "cycleColorFormat")}
            aria-label={t("screenshot.colorFormat")}
            disabled={busy}
            onClick={onCycleColorFormat}
            className="flex h-6 items-center gap-1 rounded-md bg-black/25 px-1.5 text-[11px] text-slate-200 hover:bg-white/10 cursor-pointer"
          >
            <span className="font-mono">{formatColor(color, colorFormat)}</span>
            <span className="text-[10px] text-slate-400">{colorFormat.toUpperCase()}</span>
          </button>
          {showSizes && (
            <>
              <span className="mx-1 h-5 w-px bg-white/10" />
              {WIDTHS.map((w) => (
                <button
                  key={w}
                  type="button"
                  title={`${t("screenshot.strokeWidth")} ${w}`}
                  aria-label={`${t("screenshot.strokeWidth")} ${w}`}
                  aria-pressed={strokeWidth === w}
                  disabled={busy}
                  onClick={() => onStrokeWidthChange(w)}
                  className={`px-1.5 py-0.5 rounded-md cursor-pointer text-caption ${
                    strokeWidth === w ? "bg-sky-500 text-white" : "text-slate-300 hover:bg-white/10"
                  }`}
                >
                  {w}
                </button>
              ))}
            </>
          )}
        </>
      )}
      {showColors && showNumber && <span className="mx-1 h-5 w-px bg-white/10" />}
      {showNumber && (
        <>
          <div className="flex items-center gap-0.5 rounded-md bg-black/25 px-0.5 py-0.5">
            <button
              type="button"
              title={t("screenshot.numberDecrease")}
              aria-label={t("screenshot.numberDecrease")}
              disabled={busy || selectedNumber <= 1}
              onClick={() => onStepNumber(-1)}
              className={`${chip} text-slate-200 hover:bg-white/10`}
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <span className="min-w-6 text-center text-caption font-semibold text-slate-100">{selectedNumber}</span>
            <button
              type="button"
              title={t("screenshot.numberIncrease")}
              aria-label={t("screenshot.numberIncrease")}
              disabled={busy}
              onClick={() => onStepNumber(1)}
              className={`${chip} text-slate-200 hover:bg-white/10`}
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
          </div>
          <button
            type="button"
            title={t("screenshot.numberArrow")}
            aria-label={t("screenshot.numberArrow")}
            aria-pressed={numberHasArrow}
            disabled={busy}
            onClick={onToggleNumberArrow}
            className={`${chip} ${numberHasArrow ? "bg-sky-500 text-white" : "text-slate-200 hover:bg-white/10"}`}
          >
            <ArrowUpRight className="w-4 h-4" />
          </button>
          {hasNumbers && (
            <button
              type="button"
              title={t("screenshot.renumber")}
              aria-label={t("screenshot.renumber")}
              disabled={busy}
              onClick={onRenumber}
              className={`${chip} text-slate-200 hover:bg-white/10`}
            >
              <RotateCcw className="w-4 h-4" />
            </button>
          )}
        </>
      )}
      {showArrow && (
        <>
          {(showColors || showNumber) && <span className="mx-1 h-5 w-px bg-white/10" />}
          <button
            type="button"
            title={t("screenshot.arrowDashed")}
            aria-label={t("screenshot.arrowDashed")}
            aria-pressed={arrowDashed}
            disabled={busy}
            onClick={() => onArrowDashedChange(!arrowDashed)}
            className={`px-2 py-0.5 rounded-md cursor-pointer text-caption ${
              arrowDashed ? "bg-sky-500 text-white" : "text-slate-300 hover:bg-white/10"
            }`}
          >
            {t("screenshot.arrowDashed")}
          </button>
          <button
            type="button"
            title={t("screenshot.arrowCurved")}
            aria-label={t("screenshot.arrowCurved")}
            aria-pressed={arrowCurved}
            disabled={busy}
            onClick={() => onArrowCurvedChange(!arrowCurved)}
            className={`px-2 py-0.5 rounded-md cursor-pointer text-caption ${
              arrowCurved ? "bg-sky-500 text-white" : "text-slate-300 hover:bg-white/10"
            }`}
          >
            {t("screenshot.arrowCurved")}
          </button>
        </>
      )}
    </div>
  );
}
