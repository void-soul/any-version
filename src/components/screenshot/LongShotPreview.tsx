import { useTranslation } from "react-i18next";
import { Copy, Download, FileImage, Pin, Save, X } from "lucide-react";
import type { Rect } from "./annotationModel";
import { cancelScreenshot, type LongShotResult, type ScreenshotMonitor } from "./api";
import { useImageActions } from "./useImageActions";

interface LongShotPreviewProps {
  monitor: ScreenshotMonitor;
  crop: Rect;
  result: LongShotResult;
  uiScale: number;
  error?: string;
}

const quietClose = () => {
  void cancelScreenshot().catch((err) => console.warn("[screenshot] 关闭浮层失败", err));
};

const buttonClass =
  "flex items-center gap-1 rounded-md px-2 py-1 text-caption cursor-pointer transition disabled:opacity-30 disabled:cursor-default";

/** 长截图结果预览（自动贴图失败时的兜底）：按选区屏幕宽度显示的可滚动卡片。 */
export default function LongShotPreview({ monitor, crop, result, uiScale, error }: LongShotPreviewProps) {
  const { t } = useTranslation();
  const pinRect = {
    x: monitor.x + Math.round(crop.x),
    y: monitor.y + Math.round(crop.y),
    width: result.width,
    height: result.height,
  };
  const actions = useImageActions(() => result.pngBase64, pinRect);
  const src = `data:image/png;base64,${result.pngBase64}`;
  const scale = uiScale > 0 ? uiScale : 1;
  const cardWidth = Math.max(240, Math.round(crop.width / scale));

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-4 text-slate-100">
      <div
        className="flex max-h-[90vh] max-w-[92vw] flex-col overflow-hidden rounded-lg border border-white/15 bg-slate-900/95 shadow-2xl"
        style={{ width: cardWidth }}
      >
        <div className="flex flex-wrap items-center gap-2 border-b border-white/10 px-3 py-2 text-caption">
          <span className="font-medium">{t("screenshot.longShotTitle")}</span>
          <span className="text-slate-400">
            {result.width} × {result.height}
          </span>
          <span className="flex-1" />
          <button
            type="button"
            title={t("screenshot.copyImage")}
            aria-label={t("screenshot.copyImage")}
            disabled={actions.busy}
            onClick={() => void actions.copy()}
            className={`${buttonClass} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
          >
            <Copy className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            title={t("screenshot.copyFile")}
            aria-label={t("screenshot.copyFile")}
            disabled={actions.busy}
            onClick={() => void actions.copyFile()}
            className={`${buttonClass} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
          >
            <FileImage className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            title={t("screenshot.save")}
            disabled={actions.busy}
            onClick={() => void actions.save()}
            className={`${buttonClass} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
          >
            <Download className="w-3.5 h-3.5" />
            {t("screenshot.save")}
          </button>
          <button
            type="button"
            title={t("screenshot.saveAs")}
            disabled={actions.busy}
            onClick={() => void actions.saveAs()}
            className={`${buttonClass} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
          >
            <Save className="w-3.5 h-3.5" />
            {t("screenshot.saveAs")}
          </button>
          <button
            type="button"
            title={t("screenshot.pin")}
            disabled={actions.busy}
            onClick={() => void actions.pin()}
            className={`${buttonClass} bg-sky-500/20 text-sky-200 hover:bg-sky-500/30`}
          >
            <Pin className="w-3.5 h-3.5" />
            {t("screenshot.pin")}
          </button>
          <button
            type="button"
            title={t("screenshot.close")}
            disabled={actions.busy}
            onClick={quietClose}
            className={`${buttonClass} bg-red-500/15 text-red-200 hover:bg-red-500/25`}
          >
            <X className="w-3.5 h-3.5" />
            {t("screenshot.close")}
          </button>
        </div>
        {(actions.status || error) && (
          <p role="status" className="px-3 py-1 text-caption text-amber-200 break-words">
            {actions.status || error}
          </p>
        )}
        <div className="min-h-0 flex-1 overflow-auto bg-black/40">
          <img
            src={src}
            alt={t("screenshot.longShotTitle")}
            style={{ display: "block", width: "100%", height: "auto" }}
          />
        </div>
      </div>
    </div>
  );
}
