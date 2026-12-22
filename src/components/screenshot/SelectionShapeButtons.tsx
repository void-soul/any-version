import { Circle, Lasso, Pentagon, Square } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SelectionKind } from "./selectionShape";

interface ShapeOption {
  kind: SelectionKind;
  Icon: typeof Square;
  labelKey: string;
}

const SHAPE_OPTIONS: ShapeOption[] = [
  { kind: "rect", Icon: Square, labelKey: "screenshot.shapeRect" },
  { kind: "ellipse", Icon: Circle, labelKey: "screenshot.shapeEllipse" },
  { kind: "free", Icon: Lasso, labelKey: "screenshot.shapeFree" },
  { kind: "polygon", Icon: Pentagon, labelKey: "screenshot.shapePolygon" },
];

interface SelectionShapeButtonsProps {
  kind: SelectionKind;
  onChange: (kind: SelectionKind) => void;
  /** 默认横排；左侧面板中按 2×2 网格竖排。 */
  layout?: "row" | "grid";
}

/** 选区形状切换按钮组（选择阶段顶部提示条与左侧选区调整面板共用）。 */
export default function SelectionShapeButtons({
  kind,
  onChange,
  layout = "row",
}: SelectionShapeButtonsProps) {
  const { t } = useTranslation();
  return (
    <div
      className={layout === "grid" ? "grid grid-cols-2 gap-1" : "flex items-center gap-1"}
      role="group"
      aria-label={t("screenshot.selectionShapeLabel")}
    >
      {SHAPE_OPTIONS.map(({ kind: optionKind, Icon, labelKey }) => {
        const label = t(labelKey);
        const active = kind === optionKind;
        return (
          <button
            key={optionKind}
            type="button"
            title={label}
            aria-label={label}
            aria-pressed={active}
            onClick={() => onChange(optionKind)}
            className={`flex h-7 w-7 items-center justify-center rounded-md cursor-pointer transition ${
              active ? "bg-sky-500 text-white" : "bg-white/10 text-slate-200 hover:bg-white/20"
            }`}
            style={{ pointerEvents: "auto" }}
          >
            <Icon className="h-4 w-4" />
          </button>
        );
      })}
    </div>
  );
}
