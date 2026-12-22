import { useTranslation } from "react-i18next";
import type { Rect } from "./annotationModel";

interface LongShotLivePreviewProps {
  crop: Rect;
  uiScale: number;
  /** 当前已拼接画面的缩略预览（base64 PNG）。 */
  previewBase64: string;
  /** 拼接图当前总高度（物理像素）。 */
  compositeHeight: number;
}

const PANEL_W = 160;
const HEADER_H = 24;
const GAP = 8;
const MARGIN = 8;
const GREEN = "#22c55e";

/**
 * 长截图滚动期间的实时预览：贴在选区旁边显示已拼接画面缩略图，
 * 底部绿框标出当前选区画面（最新一帧）在拼接图中的位置。
 */
export default function LongShotLivePreview({
  crop,
  uiScale,
  previewBase64,
  compositeHeight,
}: LongShotLivePreviewProps) {
  const { t } = useTranslation();
  const scale = uiScale > 0 ? uiScale : 1;
  const viewportW = window.innerWidth;
  const viewportH = window.innerHeight;
  const cropLeft = crop.x / scale;
  const cropTop = crop.y / scale;
  const cropRight = cropLeft + crop.width / scale;
  const cropW = Math.max(1, Math.round(crop.width));
  const compH = Math.max(1, Math.round(compositeHeight));
  const maxImgH = Math.max(120, Math.min(420, viewportH - MARGIN * 2 - HEADER_H));
  const top = Math.min(
    Math.max(MARGIN, cropTop),
    Math.max(MARGIN, viewportH - MARGIN - HEADER_H - maxImgH),
  );

  let left: number;
  if (cropRight + GAP + PANEL_W <= viewportW - MARGIN) {
    left = cropRight + GAP;
  } else if (cropLeft - GAP - PANEL_W >= MARGIN) {
    left = cropLeft - GAP - PANEL_W;
  } else {
    left = Math.min(Math.max(MARGIN, cropRight - PANEL_W), Math.max(MARGIN, viewportW - PANEL_W - MARGIN));
  }

  const innerW = PANEL_W - 2;
  const rawImgH = (innerW * compH) / cropW;
  const imgViewportH = Math.max(40, Math.min(rawImgH, maxImgH));
  const greenPct = Math.min(100, Math.max(1, (crop.height / compH) * 100));

  return (
    <div
      className="pointer-events-none fixed z-40 select-none overflow-hidden rounded-lg border border-white/15 bg-slate-900/95 text-slate-200 shadow-xl"
      style={{ left, top, width: PANEL_W }}
    >
      <div className="flex items-center justify-between px-2 text-[11px]" style={{ height: HEADER_H }}>
        <span>{t("screenshot.longShotPreview")}</span>
        <span className="tabular-nums text-slate-400">
          {cropW} × {compH}
        </span>
      </div>
      <div
        className="relative overflow-hidden border-t border-white/10 bg-black/40"
        style={{ height: imgViewportH }}
      >
        <div className="absolute inset-x-0 bottom-0">
          <img
            src={`data:image/png;base64,${previewBase64}`}
            alt=""
            draggable={false}
            style={{ display: "block", width: "100%", height: "auto", userSelect: "none" }}
          />
          <div
            className="absolute inset-x-0 bottom-0 box-border border-2"
            style={{
              height: `${greenPct}%`,
              borderColor: GREEN,
              background: "rgba(34, 197, 94, 0.08)",
            }}
          />
        </div>
      </div>
    </div>
  );
}
