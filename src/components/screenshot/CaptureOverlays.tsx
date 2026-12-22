import type { RefObject } from "react";
import type { EditingState } from "./AnnotationInput";
import AnnotationInput from "./AnnotationInput";
import ColorPickerPanel from "./ColorPickerPanel";
import type { ColorFormat } from "./colorFormat";
import OcrPanel from "./OcrPanel";
import QrPrompt from "./QrPrompt";
import type { ShortcutOverrides } from "./screenshotShortcuts";
import type { ColorSample } from "./useColorSampler";

interface CaptureOverlaysProps {
  label: string;
  editing: EditingState | null;
  color: string;
  uiScale: number;
  inputRef: RefObject<HTMLInputElement | null>;
  onUpdateEditing: (editing: EditingState) => void;
  onCommitEditing: () => void;
  onCancelEditing: () => void;
  ocrRequest: { png: string; autoTranslate: boolean } | null;
  onCloseOcr: () => void;
  qrVisible: boolean;
  qrCodes: string[];
  onCloseQr: () => void;
  picking: boolean;
  sample: ColorSample | null;
  colorFormat: ColorFormat;
  shortcuts: ShortcutOverrides | null;
  onCycleFormat: () => void;
  onCopyColor: () => void;
}

/** 统一界面上的浮层：文字输入、OCR 面板、二维码处理提示与取色放大镜。 */
export default function CaptureOverlays({
  label,
  editing,
  color,
  uiScale,
  inputRef,
  onUpdateEditing,
  onCommitEditing,
  onCancelEditing,
  ocrRequest,
  onCloseOcr,
  qrVisible,
  qrCodes,
  onCloseQr,
  picking,
  sample,
  colorFormat,
  shortcuts,
  onCycleFormat,
  onCopyColor,
}: CaptureOverlaysProps) {
  return (
    <>
      {editing && (
        <AnnotationInput
          editing={editing}
          color={color}
          uiScale={uiScale}
          inputRef={inputRef}
          label={label}
          onChange={(value) => onUpdateEditing({ ...editing, value })}
          onCommit={onCommitEditing}
          onCancel={onCancelEditing}
        />
      )}
      {ocrRequest && (
        <OcrPanel
          pngBase64={ocrRequest.png}
          autoTranslate={ocrRequest.autoTranslate}
          onClose={onCloseOcr}
        />
      )}
      {qrVisible && <QrPrompt codes={qrCodes} onClose={onCloseQr} />}
      {picking && (
        <ColorPickerPanel
          sample={sample}
          activeColor={color}
          format={colorFormat}
          uiScale={uiScale}
          shortcuts={shortcuts}
          onCycleFormat={onCycleFormat}
          onCopy={onCopyColor}
        />
      )}
    </>
  );
}
