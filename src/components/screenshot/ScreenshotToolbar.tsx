import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowUpRight,
  Check,
  Circle,
  Copy,
  Download,
  FileImage,
  Hash,
  Languages,
  LayoutGrid,
  Minus,
  MousePointer2,
  Pencil,
  Pin,
  Redo2,
  Save,
  ScanText,
  ScrollText,
  Square,
  Type,
  Undo2,
  Video,
  X,
} from "lucide-react";
import type { ToolKind } from "./annotationModel";
import type { ColorFormat } from "./colorFormat";
import {
  bindingFor,
  toolShortcutKey,
  type ShortcutActionId,
  type ShortcutOverrides,
} from "./screenshotShortcuts";
import ToolOptionsBar from "./ToolOptionsBar";

const TOOLS: Array<{ kind: ToolKind; icon: typeof Square; labelKey: string }> = [
  { kind: "select", icon: MousePointer2, labelKey: "screenshot.toolSelect" },
  { kind: "rect", icon: Square, labelKey: "screenshot.toolRect" },
  { kind: "ellipse", icon: Circle, labelKey: "screenshot.toolEllipse" },
  { kind: "arrow", icon: ArrowUpRight, labelKey: "screenshot.toolArrow" },
  { kind: "line", icon: Minus, labelKey: "screenshot.toolLine" },
  { kind: "pen", icon: Pencil, labelKey: "screenshot.toolPen" },
  { kind: "mosaic", icon: LayoutGrid, labelKey: "screenshot.toolMosaic" },
  { kind: "text", icon: Type, labelKey: "screenshot.toolText" },
  { kind: "number", icon: Hash, labelKey: "screenshot.toolNumber" },
];

export interface ScreenshotToolbarProps {
  /** capture：截图浮层完整工具条；edit：贴图编辑窗口（无 OCR/长截图/录制/贴图，改为更新贴图）。 */
  mode?: "capture" | "edit";
  /** 用户自定义快捷键覆盖表（用于按钮提示显示当前键位）。 */
  shortcuts?: ShortcutOverrides | null;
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
  arrowStyleVisible: boolean;
  arrowDashed: boolean;
  arrowCurved: boolean;
  onArrowDashedChange: (dashed: boolean) => void;
  onArrowCurvedChange: (curved: boolean) => void;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  selectedNumber: number | null;
  numberHasArrow: boolean;
  hasNumbers: boolean;
  onStepNumber: (delta: number) => void;
  onToggleNumberArrow: () => void;
  onRenumber: () => void;
  busy: boolean;
  status: string;
  onCopy: () => void;
  /** 复制文件（把 PNG 写成临时文件后以文件形式入剪贴板）。 */
  onCopyFile?: () => void;
  onSave: () => void;
  /** 另存为（弹出保存对话框，保存后把所选目录记为默认保存目录）。 */
  onSaveAs?: () => void;
  onCancel: () => void;
  recordFormat?: "mp4" | "gif";
  onRecordFormatChange?: (format: "mp4" | "gif") => void;
  recordMode?: boolean;
  /** 录像编辑模式：隐藏 OCR/翻译/长截图/录制/贴图，保留标注与复制/保存/关闭。 */
  recorded?: boolean;
  /** 导出带标注视频的进度 0..1；null 表示未在导出。 */
  progress?: number | null;
  onEnterRecordMode?: () => void;
  onExitRecordMode?: () => void;
  onStartRecord?: () => void;
  onOcr?: () => void;
  onTranslate?: () => void;
  onLongShot?: () => void;
  onPin?: () => void;
  applyLabel?: string;
  onApply?: () => void;
  style?: CSSProperties;
}

const iconButton =
  "flex h-7 w-7 items-center justify-center rounded-md cursor-pointer transition disabled:opacity-30 disabled:cursor-default";

const Divider = () => <span className="mx-0.5 h-5 w-px bg-white/10" />;

/** 截图标注工具栏：主条为图标工具 + 高频动作；颜色/线宽/编号控制按需出现在第二行；录制时整条切换为录制选项。 */
export default function ScreenshotToolbar(props: ScreenshotToolbarProps) {
  const { t } = useTranslation();
  const {
    mode = "capture", shortcuts,
    tool, onToolChange, color, onColorChange, colorFormat, onCycleColorFormat, picking,
    onTogglePicker, strokeWidth, onStrokeWidthChange,
    canUndo, canRedo, onUndo, onRedo,
    selectedNumber, numberHasArrow, hasNumbers, onStepNumber, onToggleNumberArrow, onRenumber,
    busy, status, onCopy, onCopyFile, onSave, onSaveAs, onCancel,
    recordFormat = "mp4", onRecordFormatChange, recordMode = false, recorded = false,
    progress = null, onEnterRecordMode, onExitRecordMode, onStartRecord, onOcr, onTranslate,
    onLongShot, onPin, applyLabel, onApply, style,
  } = props;

  const withHint = (label: string, id: ShortcutActionId) => {
    const key = bindingFor(shortcuts, id);
    return key ? `${label} (${key})` : label;
  };
  const withToolHint = (label: string, kind: ToolKind) => {
    const key = toolShortcutKey(kind, shortcuts);
    return key ? `${label} (${key})` : label;
  };

  const formatChip = (value: "mp4" | "gif", label: string) => (
    <button
      type="button"
      aria-pressed={recordFormat === value}
      disabled={busy}
      onClick={() => onRecordFormatChange?.(value)}
      className={`h-7 min-w-12 rounded-md px-2 text-caption font-semibold cursor-pointer transition ${
        recordFormat === value ? "bg-sky-500 text-white" : "text-slate-200 hover:bg-white/10"
      }`}
    >
      {label}
    </button>
  );

  const recording = mode === "capture" && recordMode && !recorded;
  const exportPercent = progress === null ? 0 : Math.round(Math.min(1, Math.max(0, progress)) * 100);

  return (
    <div style={style} className="fixed z-40 select-none">
      <div className="flex flex-col items-start gap-1">
        {recording ? (
          <div className="flex items-center gap-1 rounded-lg border border-white/10 bg-slate-900/95 px-2 py-1.5 shadow-xl text-slate-200">
            <span className="px-1 text-caption text-slate-400" title={t("screenshot.recordFormat")}>
              {t("screenshot.recordFormat")}
            </span>
            {formatChip("mp4", "MP4")}
            {formatChip("gif", "GIF")}
            <Divider />
            <button
              type="button"
              title={t("screenshot.cancel")}
              aria-label={t("screenshot.cancel")}
              disabled={busy}
              onClick={onExitRecordMode}
              className={`${iconButton} text-slate-300 hover:bg-white/10`}
            >
              <X className="w-4 h-4" />
            </button>
            <button
              type="button"
              title={t("screenshot.recordStart")}
              aria-label={t("screenshot.recordStart")}
              disabled={busy}
              onClick={onStartRecord}
              className={`${iconButton} hover:bg-white/10`}
            >
              <span className="h-3.5 w-3.5 rounded-full bg-red-500" />
            </button>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-0.5 rounded-lg border border-white/10 bg-slate-900/95 px-2 py-1.5 shadow-xl text-slate-200">
              {TOOLS.map(({ kind, icon: Icon, labelKey }) => (
                <button
                  key={kind}
                  type="button"
                  title={withToolHint(t(labelKey), kind)}
                  aria-label={t(labelKey)}
                  aria-pressed={tool === kind}
                  disabled={busy}
                  onClick={() => onToolChange(kind)}
                  className={`${iconButton} ${
                    tool === kind ? "bg-sky-500 text-white" : "text-slate-300 hover:bg-white/10 hover:text-white"
                  }`}
                >
                  <Icon className="w-4 h-4" />
                </button>
              ))}
              <Divider />
              <button
                type="button"
                title={withHint(t("screenshot.undo"), "undo")}
                aria-label={t("screenshot.undo")}
                disabled={!canUndo || busy}
                onClick={onUndo}
                className={`${iconButton} text-slate-300 hover:bg-white/10`}
              >
                <Undo2 className="w-4 h-4" />
              </button>
              <button
                type="button"
                title={withHint(t("screenshot.redo"), "redo")}
                aria-label={t("screenshot.redo")}
                disabled={!canRedo || busy}
                onClick={onRedo}
                className={`${iconButton} text-slate-300 hover:bg-white/10`}
              >
                <Redo2 className="w-4 h-4" />
              </button>
              <Divider />
              {mode === "edit" ? (
                <>
                  <button
                    type="button"
                    title={withHint(t("screenshot.copyImage"), "copy")}
                    aria-label={t("screenshot.copyImage")}
                    disabled={busy}
                    onClick={onCopy}
                    className={`${iconButton} text-sky-300 hover:bg-white/10`}
                  >
                    <Copy className="w-4 h-4" />
                  </button>
                  {onCopyFile && (
                    <button
                      type="button"
                      title={t("screenshot.copyFile")}
                      aria-label={t("screenshot.copyFile")}
                      disabled={busy}
                      onClick={onCopyFile}
                      className={`${iconButton} text-sky-300 hover:bg-white/10`}
                    >
                      <FileImage className="w-4 h-4" />
                    </button>
                  )}
                  <button
                    type="button"
                    title={withHint(t("screenshot.pinEditSave"), "save")}
                    aria-label={t("screenshot.pinEditSave")}
                    disabled={busy}
                    onClick={onSave}
                    className={`${iconButton} text-sky-300 hover:bg-white/10`}
                  >
                    <Download className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={t("screenshot.pinEditClose")}
                    aria-label={t("screenshot.pinEditClose")}
                    disabled={busy}
                    onClick={onCancel}
                    className={`${iconButton} text-red-300 hover:bg-red-500/15`}
                  >
                    <X className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={applyLabel ?? t("screenshot.pinEditUpdate")}
                    aria-label={applyLabel ?? t("screenshot.pinEditUpdate")}
                    disabled={busy}
                    onClick={onApply}
                    className="ml-1 flex items-center gap-1 rounded-md bg-sky-500 px-2.5 py-1 text-caption font-semibold text-white cursor-pointer transition hover:bg-sky-400 disabled:opacity-30 disabled:cursor-default"
                  >
                    <Check className="w-4 h-4" />
                    <span>{applyLabel ?? t("screenshot.pinEditUpdate")}</span>
                  </button>
                </>
              ) : recorded ? (
                <>
                  <button
                    type="button"
                    title={withHint(t("screenshot.save"), "save")}
                    aria-label={t("screenshot.save")}
                    disabled={busy}
                    onClick={onSave}
                    className={`${iconButton} text-sky-300 hover:bg-white/10`}
                  >
                    <Download className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={t("screenshot.cancel")}
                    aria-label={t("screenshot.cancel")}
                    disabled={busy}
                    onClick={onCancel}
                    className={`${iconButton} text-red-300 hover:bg-red-500/15`}
                  >
                    <X className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.copyFile"), "copy")}
                    aria-label={t("screenshot.copyFile")}
                    disabled={busy}
                    onClick={onCopy}
                    className={`${iconButton} ml-1 bg-sky-500 text-white hover:bg-sky-400`}
                  >
                    <Copy className="w-4 h-4" />
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    title={withHint(t("screenshot.toolOcr"), "ocr")}
                    aria-label={t("screenshot.toolOcr")}
                    disabled={busy}
                    onClick={onOcr}
                    className={`${iconButton} text-sky-200 hover:bg-white/10`}
                  >
                    <ScanText className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.toolTranslate"), "translate")}
                    aria-label={t("screenshot.toolTranslate")}
                    disabled={busy}
                    onClick={onTranslate}
                    className={`${iconButton} text-sky-200 hover:bg-white/10`}
                  >
                    <Languages className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.longShot"), "longShot")}
                    aria-label={t("screenshot.longShot")}
                    disabled={busy}
                    onClick={onLongShot}
                    className={`${iconButton} text-sky-200 hover:bg-white/10`}
                  >
                    <ScrollText className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.record"), "record")}
                    aria-label={t("screenshot.record")}
                    disabled={busy}
                    onClick={onEnterRecordMode}
                    className={`${iconButton} text-red-300 hover:bg-white/10`}
                  >
                    <Video className="w-4 h-4" />
                  </button>
                  <Divider />
                  <button
                    type="button"
                    title={withHint(t("screenshot.pin"), "pin")}
                    aria-label={t("screenshot.pin")}
                    disabled={busy}
                    onClick={onPin}
                    className={`${iconButton} text-sky-300 hover:bg-white/10`}
                  >
                    <Pin className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.save"), "save")}
                    aria-label={t("screenshot.save")}
                    disabled={busy}
                    onClick={onSave}
                    className={`${iconButton} text-sky-300 hover:bg-white/10`}
                  >
                    <Download className="w-4 h-4" />
                  </button>
                  {onSaveAs && (
                    <button
                      type="button"
                      title={t("screenshot.saveAs")}
                      aria-label={t("screenshot.saveAs")}
                      disabled={busy}
                      onClick={onSaveAs}
                      className={`${iconButton} text-sky-300 hover:bg-white/10`}
                    >
                      <Save className="w-4 h-4" />
                    </button>
                  )}
                  <button
                    type="button"
                    title={t("screenshot.cancel")}
                    aria-label={t("screenshot.cancel")}
                    disabled={busy}
                    onClick={onCancel}
                    className={`${iconButton} text-red-300 hover:bg-red-500/15`}
                  >
                    <X className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    title={withHint(t("screenshot.copyImage"), "copy")}
                    aria-label={t("screenshot.copyImage")}
                    disabled={busy}
                    onClick={onCopy}
                    className={`${iconButton} ml-1 bg-sky-500 text-white hover:bg-sky-400`}
                  >
                    <Copy className="w-4 h-4" />
                  </button>
                  {onCopyFile && (
                    <button
                      type="button"
                      title={t("screenshot.copyFile")}
                      aria-label={t("screenshot.copyFile")}
                      disabled={busy}
                      onClick={onCopyFile}
                      className={`${iconButton} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
                    >
                      <FileImage className="w-4 h-4" />
                    </button>
                  )}
                </>
              )}
            </div>
            <ToolOptionsBar
              shortcuts={shortcuts}
              tool={tool}
              color={color}
              onColorChange={onColorChange}
              colorFormat={colorFormat}
              onCycleColorFormat={onCycleColorFormat}
              picking={picking}
              onTogglePicker={onTogglePicker}
              strokeWidth={strokeWidth}
              onStrokeWidthChange={onStrokeWidthChange}
              arrowStyleVisible={props.arrowStyleVisible}
              arrowDashed={props.arrowDashed}
              arrowCurved={props.arrowCurved}
              onArrowDashedChange={props.onArrowDashedChange}
              onArrowCurvedChange={props.onArrowCurvedChange}
              selectedNumber={selectedNumber}
              numberHasArrow={numberHasArrow}
              hasNumbers={hasNumbers}
              busy={busy}
              onStepNumber={onStepNumber}
              onToggleNumberArrow={onToggleNumberArrow}
              onRenumber={onRenumber}
            />
          </>
        )}
        {progress !== null && (
          <div className="flex items-center gap-2 rounded-md bg-slate-900/90 px-2 py-1 text-caption text-sky-200">
            <span className="whitespace-nowrap">{t("screenshot.videoExporting")}</span>
            <div className="h-1.5 w-40 overflow-hidden rounded-full bg-white/15">
              <div
                className="h-full rounded-full bg-sky-400 transition-[width] duration-150"
                style={{ width: `${exportPercent}%` }}
              />
            </div>
            <span className="w-9 text-right tabular-nums">{exportPercent}%</span>
          </div>
        )}
        {status && (
          <p
            role="status"
            className="max-w-[620px] rounded-md bg-slate-900/90 px-2 py-1 text-caption text-amber-200 break-words"
          >
            {status}
          </p>
        )}
      </div>
    </div>
  );
}
