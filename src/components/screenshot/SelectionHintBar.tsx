import { useTranslation } from "react-i18next";
import { Pipette } from "lucide-react";
import { ACCENT } from "./render";
import SelectionShapeButtons from "./SelectionShapeButtons";
import type { SelectionKind } from "./selectionShape";

interface SelectionHintBarProps {
  notice: string;
  noticeError: boolean;
  hintText: string;
  picking: boolean;
  kind: SelectionKind;
  onKindChange: (kind: SelectionKind) => void;
  pickerLabel: string;
  onTogglePicker: () => void;
}

/** 未形成选区前的顶部提示条：提示文案、形状切换与取色入口。 */
export default function SelectionHintBar({
  notice,
  noticeError,
  hintText,
  picking,
  kind,
  onKindChange,
  pickerLabel,
  onTogglePicker,
}: SelectionHintBarProps) {
  const { t } = useTranslation();
  return (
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
        zIndex: 30,
      }}
    >
      <span>{notice || hintText}</span>
      {!picking && <SelectionShapeButtons kind={kind} onChange={onKindChange} />}
      <button
        type="button"
        title={pickerLabel}
        aria-label={t("screenshot.toolPick")}
        aria-pressed={picking}
        onMouseDown={(event) => event.preventDefault()}
        onClick={onTogglePicker}
        style={{
          pointerEvents: "auto",
          display: "flex",
          alignItems: "center",
          gap: 4,
          padding: "2px 8px",
          borderRadius: 6,
          fontSize: 12,
          cursor: "pointer",
          color: picking ? "#ffffff" : "#e2e8f0",
          background: picking ? "#0ea5e9" : "rgba(255,255,255,0.1)",
        }}
      >
        <Pipette className="w-3.5 h-3.5" />
        {pickerLabel}
      </button>
    </div>
  );
}
