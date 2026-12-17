import { ACCENT } from "./render";
import type { Rect } from "./annotationModel";

interface LongShotFrameProps {
  crop: Rect;
  uiScale: number;
}

/** 长截图滚动期间的全屏浮层画面：选区内透明（透出下方实时窗口），选区外暗化并保留高亮边框。 */
export default function LongShotFrame({ crop, uiScale }: LongShotFrameProps) {
  const scale = uiScale > 0 ? uiScale : 1;
  const left = crop.x / scale;
  const top = crop.y / scale;
  const width = crop.width / scale;
  const height = crop.height / scale;
  return (
    <div className="fixed inset-0 overflow-hidden bg-transparent pointer-events-none select-none">
      <div
        style={{
          position: "fixed",
          left,
          top,
          width,
          height,
          boxSizing: "border-box",
          border: `2px solid ${ACCENT}`,
          boxShadow: "0 0 0 9999px rgba(0, 0, 0, 0.42)",
        }}
      />
    </div>
  );
}
