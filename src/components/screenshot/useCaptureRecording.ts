import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  onRecordingFailed,
  onRecordingReady,
  startRecording,
  type RecordingReadyEvent,
  type ScreenshotMonitor,
} from "./api";

/** 截图统一界面里的录制状态：格式选择、录制中隐藏浮层、完成后进入录像编辑。 */
export function useCaptureRecording(monitor: ScreenshotMonitor) {
  const { t } = useTranslation();
  const [recordMode, setRecordMode] = useState(false);
  const [recordFormat, setRecordFormat] = useState<"mp4" | "gif">("mp4");
  const [recordCursor, setRecordCursor] = useState(true);
  const [recordClickEffect, setRecordClickEffect] = useState(true);
  const [recording, setRecording] = useState(false);
  const [recorded, setRecorded] = useState<RecordingReadyEvent | null>(null);
  const [status, setStatus] = useState({ message: "", seq: 0 });
  const reportStatus = (message: string) =>
    setStatus((prev) => ({ message, seq: prev.seq + 1 }));

  useEffect(() => {
    let disposed = false;
    let offReady: (() => void) | null = null;
    let offFailed: (() => void) | null = null;
    void onRecordingReady((payload) => {
      if (disposed) return;
      setRecording(false);
      setRecordMode(false);
      setRecorded(payload);
      reportStatus(
        payload.limitReached
          ? t("screenshot.recordingLimitReached")
          : t("screenshot.recordingEditHint"),
      );
    })
      .then((off) => {
        if (disposed) off();
        else offReady = off;
      })
      .catch((err) => console.warn("[screenshot] 监听录像就绪事件失败", err));
    void onRecordingFailed((message) => {
      if (disposed) return;
      setRecording(false);
      setRecordMode(false);
      setRecorded(null);
      reportStatus(message || t("screenshot.recordingFailed"));
    })
      .then((off) => {
        if (disposed) off();
        else offFailed = off;
      })
      .catch((err) => console.warn("[screenshot] 监听录像失败事件失败", err));
    return () => {
      disposed = true;
      offReady?.();
      offFailed?.();
    };
  }, [t]);

  const startRecord = (crop: { x: number; y: number; width: number; height: number }) => {
    setRecording(true);
    setRecordMode(false);
    void startRecording({
      monitor: monitor.index,
      x: Math.max(0, Math.round(crop.x)),
      y: Math.max(0, Math.round(crop.y)),
      width: Math.max(1, Math.round(crop.width)),
      height: Math.max(1, Math.round(crop.height)),
      format: recordFormat,
      cursor: recordCursor,
      clickEffect: recordClickEffect,
    }).catch((err) => {
      setRecording(false);
      reportStatus(String(err));
    });
  };

  return {
    recordMode,
    setRecordMode,
    recordFormat,
    setRecordFormat,
    recordCursor,
    setRecordCursor,
    recordClickEffect,
    setRecordClickEffect,
    recording,
    recorded,
    statusMessage: status.message,
    statusSeq: status.seq,
    startRecord,
  };
}
