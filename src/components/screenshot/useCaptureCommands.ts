import type { TFunction } from "i18next";
import type { Annotation, Rect, ToolKind } from "./annotationModel";
import type { ColorFormat } from "./colorFormat";
import { formatColor } from "./colorFormat";
import { renderSelectionPng } from "./exportImage";
import type { SelectionShape } from "./selectionShape";
import type { ColorSample } from "./useColorSampler";
import type { LongShotState } from "./useLongShot";

interface SamplerLike {
  picking: boolean;
  sample: ColorSample | null;
  stopPicking: () => void;
  togglePicking: () => void;
}

interface CaptureCommandsOptions {
  t: TFunction;
  selection: SelectionShape | null;
  hasSelection: boolean;
  crop: Rect;
  bg: ImageBitmap;
  annotations: Annotation[];
  setStatus: (value: string) => void;
  longShot: Pick<LongShotState, "start" | "running" | "result">;
  startRecord: (crop: Rect) => void;
  recorded: boolean;
  sampler: SamplerLike;
  color: string;
  colorFormat: ColorFormat;
  setTool: (tool: ToolKind) => void;
  setColor: (color: string) => void;
  setNotice: (value: string) => void;
  setNoticeError: (value: boolean) => void;
  setOcrRequest: (value: { png: string; autoTranslate: boolean } | null) => void;
  selectedId: number | null;
  setSelectedId: (id: number | null) => void;
  selectionBack: () => "consumed" | "cancel";
  beforeLongShot: () => void;
  onQuit: () => void;
}

/** 统一界面的操作命令：OCR/长截图/录制/取色复制/工具颜色切换与逐级返回。 */
export function useCaptureCommands(options: CaptureCommandsOptions) {
  const {
    t,
    selection,
    hasSelection,
    crop,
    bg,
    annotations,
    setStatus,
    longShot,
    startRecord,
    recorded,
    sampler,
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
    beforeLongShot,
    onQuit,
  } = options;

  const handleOcr = (autoTranslate: boolean) => {
    if (!selection) return;
    try {
      setOcrRequest({
        png: renderSelectionPng(bg, crop, annotations, selection),
        autoTranslate,
      });
    } catch (err) {
      setStatus(String(err));
    }
  };

  const handleLongShot = () => {
    if (!selection) return;
    beforeLongShot();
    longShot.start();
  };

  const handleRecord = () => {
    if (!selection) return;
    beforeLongShot();
    startRecord(crop);
  };

  const reportColorStatus = (message: string, isError: boolean) => {
    if (hasSelection) setStatus(message);
    else {
      setNotice(message);
      setNoticeError(isError);
    }
  };

  const handleCopyColor = () => {
    const value = formatColor(sampler.sample?.color ?? color, colorFormat);
    void navigator.clipboard
      .writeText(value)
      .then(() => reportColorStatus(t("screenshot.colorValueCopied", { value }), false))
      .catch((err) => reportColorStatus(String(err), true));
  };

  const handleToolChange = (next: ToolKind) => {
    sampler.stopPicking();
    setTool(next);
  };

  const handleColorChange = (next: string) => {
    sampler.stopPicking();
    setColor(next);
  };

  const togglePicker = () => {
    setNotice("");
    setNoticeError(false);
    if (sampler.picking) sampler.stopPicking();
    else sampler.togglePicking();
  };

  const handleBack = () => {
    if (longShot.running || longShot.result || recorded) {
      onQuit();
      return;
    }
    if (selectedId !== null) {
      setSelectedId(null);
      return;
    }
    if (selectionBack() === "cancel") onQuit();
  };

  return {
    handleOcr,
    handleLongShot,
    handleRecord,
    handleCopyColor,
    handleToolChange,
    handleColorChange,
    togglePicker,
    handleBack,
  };
}
