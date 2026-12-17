import type { RefObject } from "react";
import { TEXT_FONT_SIZE } from "./annotationModel";

export interface EditingState {
  id: number | null;
  value: string;
  x: number;
  y: number;
}

interface AnnotationInputProps {
  editing: EditingState;
  color: string;
  uiScale: number;
  inputRef: RefObject<HTMLInputElement | null>;
  label: string;
  /** 画布左上角在视口中的 CSS 偏移（贴图编辑窗口画布居中时使用）。 */
  origin?: { x: number; y: number };
  onChange: (value: string) => void;
  onCommit: () => void;
  onCancel: () => void;
}

/** 文字标注的行内输入框：停止事件冒泡，避免画布抢焦点或触发快捷键。 */
export default function AnnotationInput({
  editing,
  color,
  uiScale,
  inputRef,
  label,
  origin = { x: 0, y: 0 },
  onChange,
  onCommit,
  onCancel,
}: AnnotationInputProps) {
  return (
    <input
      ref={inputRef}
      value={editing.value}
      aria-label={label}
      onPointerDown={(event) => event.stopPropagation()}
      onMouseDown={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      onChange={(event) => onChange(event.target.value)}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Enter") {
          event.preventDefault();
          onCommit();
        } else if (event.key === "Escape") {
          event.preventDefault();
          onCancel();
        }
      }}
      onBlur={onCommit}
      style={{
        position: "fixed",
        left: origin.x + editing.x / uiScale,
        top: origin.y + editing.y / uiScale,
        zIndex: 50,
        minWidth: 96,
        padding: "0 2px",
        fontSize: TEXT_FONT_SIZE,
        lineHeight: 1.2,
        color,
        background: "rgba(15,23,42,0.55)",
        border: "1px solid #38bdf8",
        borderRadius: 4,
        outline: "none",
      }}
    />
  );
}
