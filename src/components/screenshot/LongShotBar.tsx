import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { cancelScreenshot, finishLongShot, getLongShotStatus, type LongShotStatus } from "./api";

/** 长截图独立进度条窗口（popup=screenshot-longshot）：轮询后端口径，提供完成/取消按钮。 */
export default function LongShotBar() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<LongShotStatus | null>(null);
  const [finishing, setFinishing] = useState(false);
  const [actionError, setActionError] = useState("");

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";
    document.body.style.margin = "0";
  }, []);

  useEffect(() => {
    let disposed = false;
    const tick = async () => {
      try {
        const next = await getLongShotStatus();
        if (!disposed) setStatus(next);
      } catch (err) {
        console.warn("[screenshot] 读取长截图状态失败", err);
      }
    };
    void tick();
    const timer = window.setInterval(() => void tick(), 200);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, []);

  const busy = finishing || Boolean(status?.finishing);
  const frames = status?.frames ?? 0;
  const height = status?.height ?? 0;

  const finish = () => {
    if (busy) return;
    setFinishing(true);
    setActionError("");
    void finishLongShot().catch((err) => {
      setFinishing(false);
      setActionError(String(err));
    });
  };

  const cancel = () => {
    setActionError("");
    void cancelScreenshot().catch((err) => setActionError(String(err)));
  };

  return (
    <div className="fixed inset-0 flex items-center justify-center bg-transparent select-none">
      <div className="flex h-full w-full items-center gap-2 rounded-lg border border-white/15 bg-slate-900/95 px-3 text-slate-100">
        <Loader2 className="w-4 h-4 shrink-0 animate-spin text-sky-300" />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[12px]">
            {busy
              ? t("screenshot.longShotFinishing")
              : t("screenshot.longShotRunning", { frames, height })}
          </div>
          <div className="truncate text-[10px] text-slate-400">
            {actionError || t("screenshot.longShotManualHint")}
          </div>
        </div>
        <button
          type="button"
          title={`${t("screenshot.longShotFinish")} (Enter)`}
          disabled={busy}
          onClick={finish}
          className="shrink-0 rounded-md bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-sky-400 disabled:opacity-30 disabled:cursor-default cursor-pointer"
        >
          {t("screenshot.longShotFinish")}
        </button>
        <button
          type="button"
          title={`${t("screenshot.cancel")} (Esc)`}
          onClick={cancel}
          className="shrink-0 rounded-md bg-red-500/80 px-2 py-1 text-[11px] text-white hover:bg-red-400 cursor-pointer"
        >
          {t("screenshot.cancel")}
        </button>
      </div>
    </div>
  );
}
