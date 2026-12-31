import { MousePointer2, MousePointerClick, X } from "lucide-react";
import { useTranslation } from "react-i18next";

export interface RecordingOptionsBarProps {
  recordFormat: "mp4" | "gif";
  onRecordFormatChange?: (format: "mp4" | "gif") => void;
  recordCursor: boolean;
  onToggleRecordCursor?: (enabled: boolean) => void;
  recordClickEffect: boolean;
  onToggleRecordClickEffect?: (enabled: boolean) => void;
  busy: boolean;
  onExitRecordMode?: () => void;
  onStartRecord?: () => void;
}

const iconButton =
  "flex h-7 w-7 items-center justify-center rounded-md cursor-pointer transition disabled:opacity-30 disabled:cursor-default";

const Divider = () => <span className="mx-0.5 h-5 w-px bg-white/10" />;

const toggleChip = (active: boolean) =>
  `flex h-7 items-center gap-1 rounded-md px-2 text-caption cursor-pointer transition disabled:opacity-30 ${
    active ? "bg-sky-500/20 text-sky-200" : "text-slate-400 hover:bg-white/10"
  }`;

/** 录制模式下的选项条：格式、鼠标指针、点击特效与开始/取消。 */
export default function RecordingOptionsBar(props: RecordingOptionsBarProps) {
  const { t } = useTranslation();
  const {
    recordFormat,
    onRecordFormatChange,
    recordCursor,
    onToggleRecordCursor,
    recordClickEffect,
    onToggleRecordClickEffect,
    busy,
    onExitRecordMode,
    onStartRecord,
  } = props;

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

  return (
    <div className="flex items-center gap-1 rounded-lg border border-white/10 bg-slate-900/95 px-2 py-1.5 shadow-xl text-slate-200">
      <span className="px-1 text-caption text-slate-400" title={t("screenshot.recordFormat")}>
        {t("screenshot.recordFormat")}
      </span>
      {formatChip("mp4", "MP4")}
      {formatChip("gif", "GIF")}
      <Divider />
      <button
        type="button"
        title={t("screenshot.recordCursor")}
        aria-label={t("screenshot.recordCursor")}
        aria-pressed={recordCursor}
        disabled={busy}
        onClick={() => onToggleRecordCursor?.(!recordCursor)}
        className={toggleChip(recordCursor)}
      >
        <MousePointer2 className="w-3.5 h-3.5" />
        <span>{t("screenshot.recordCursor")}</span>
      </button>
      <button
        type="button"
        title={t("screenshot.recordClickEffect")}
        aria-label={t("screenshot.recordClickEffect")}
        aria-pressed={recordClickEffect}
        disabled={busy}
        onClick={() => onToggleRecordClickEffect?.(!recordClickEffect)}
        className={toggleChip(recordClickEffect)}
      >
        <MousePointerClick className="w-3.5 h-3.5" />
        <span>{t("screenshot.recordClickEffect")}</span>
      </button>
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
  );
}
