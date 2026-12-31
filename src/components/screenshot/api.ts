import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface ScreenshotMonitor {
  index: number;
  x: number;
  y: number;
  width: number;
  height: number;
  primary: boolean;
}

export interface ScreenshotWindowRect {
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ScreenshotSessionInfo {
  monitors: ScreenshotMonitor[];
  windows: ScreenshotWindowRect[];
}

export interface PinRequest {
  pngBase64: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export function getSessionInfo(): Promise<ScreenshotSessionInfo> {
  return invoke<ScreenshotSessionInfo>("screenshot_session_info");
}

/** 监听后端「会话已就绪」事件，唤醒隐藏窗口中等待取图的浮层。 */
export function onSessionReady(handler: () => void): Promise<() => void> {
  return listen("screenshot-session-ready", () => handler());
}

/** 浮层首帧绘制完成后上报端到端耗时（后端写入 exit.log）。 */
export function reportOverlayReady(
  monitor: number,
  pageMs: number,
  fetchMs: number,
  decodeMs: number,
): Promise<void> {
  return invoke("screenshot_overlay_ready", {
    monitor,
    pageMs: Math.max(0, Math.round(pageMs)),
    fetchMs: Math.max(0, Math.round(fetchMs)),
    decodeMs: Math.max(0, Math.round(decodeMs)),
  });
}

export async function getFrameBlob(monitor: number): Promise<Blob> {
  const buffer = await invoke<ArrayBuffer>("screenshot_frame", { monitor });
  return new Blob([buffer], { type: "image/png" });
}

export type CopyMode = "image" | "file";

export function copyImageToClipboard(
  pngBase64: string,
  video?: VideoExportRequest | null,
  mode: CopyMode = "image",
): Promise<void> {
  return invoke("screenshot_copy", { pngBase64, video: video ?? null, mode });
}

export function saveImageToFile(
  pngBase64: string,
  video?: VideoExportRequest | null,
  targetPath?: string | null,
): Promise<string> {
  return invoke<string>("screenshot_save", {
    pngBase64,
    video: video ?? null,
    targetPath: targetPath ?? null,
  });
}

/** 当前数据目录（用于展示/构造默认保存路径）。 */
export function getDataDir(): Promise<string> {
  return invoke<string>("get_data_dir_cmd");
}

export function createPin(request: PinRequest): Promise<number> {
  return invoke<number>("screenshot_pin", {
    pngBase64: request.pngBase64,
    x: request.x,
    y: request.y,
    width: request.width,
    height: request.height,
  });
}

export function cancelScreenshot(): Promise<void> {
  return invoke("screenshot_cancel");
}

export async function getPinBlob(id: number, mime = "image/png"): Promise<Blob> {
  const buffer = await invoke<ArrayBuffer>("screenshot_pin_frame", { id });
  return new Blob([buffer], { type: mime });
}

export function closePin(id: number): Promise<void> {
  return invoke("screenshot_close_pin", { id });
}

export interface PinMenuLabels {
  edit: string;
  invert: string;
  opacity: string;
  resetSize: string;
  openFolder: string;
  devtools: string;
  close: string;
}

export function showPinMenu(
  id: number,
  labels: PinMenuLabels,
  invert: boolean,
  opacity: number,
): Promise<void> {
  return invoke("screenshot_pin_menu", { id, labels, invert, opacity });
}

export function openPinEdit(id: number, invert: boolean): Promise<void> {
  return invoke("screenshot_pin_edit", { id, invert });
}

export function updatePin(id: number, pngBase64: string): Promise<void> {
  return invoke("screenshot_pin_update", { id, pngBase64 });
}

export function onPinAction(handler: (action: string) => void): Promise<() => void> {
  return listen<string>("screenshot-pin-action", (event) => handler(event.payload));
}

export function onPinUpdated(handler: () => void): Promise<() => void> {
  return listen("screenshot-pin-updated", () => handler());
}

export interface ScreenshotHistoryEntry {
  id: string;
  width: number;
  height: number;
  bytes: number;
  createdAt: number;
  source: string;
  savedPath?: string | null;
}

export function startScreenshot(): Promise<void> {
  return invoke("screenshot_start");
}

export function listHistory(): Promise<ScreenshotHistoryEntry[]> {
  return invoke<ScreenshotHistoryEntry[]>("screenshot_history_list");
}

export async function getHistoryBlob(id: string): Promise<Blob> {
  const buffer = await invoke<ArrayBuffer>("screenshot_history_image", { id });
  return new Blob([buffer], { type: "image/png" });
}

export function copyHistoryToClipboard(id: string, mode: CopyMode = "image"): Promise<void> {
  return invoke("screenshot_history_copy", { id, mode });
}

export function pinHistory(id: string): Promise<number> {
  return invoke<number>("screenshot_history_pin", { id });
}

export function revealHistory(id: string): Promise<void> {
  return invoke("screenshot_history_reveal", { id });
}

export function deleteHistory(id: string): Promise<void> {
  return invoke("screenshot_history_delete", { id });
}

export function clearHistory(): Promise<void> {
  return invoke("screenshot_history_clear");
}

export interface LongShotEvent {
  phase: string;
  frames: number;
  height: number;
  message?: string | null;
  /** 当前已拼接画面的缩略预览 PNG（base64），仅 started/progress 携带。 */
  previewBase64?: string | null;
}

export interface LongShotResult {
  pngBase64: string;
  width: number;
  height: number;
}

export interface LongShotStatus {
  running: boolean;
  finishing: boolean;
  frames: number;
  height: number;
}

export interface VideoMosaic {
  x: number;
  y: number;
  width: number;
  height: number;
  block: number;
}

export interface VideoExportRequest {
  mosaics: VideoMosaic[];
}

export interface RecordingStatus {
  active: boolean;
  frames: number;
  elapsedMs: number;
  format: string;
  resultPath?: string | null;
  error?: string | null;
  limitReached: boolean;
  /** 停止后正在编码。 */
  encoding: boolean;
  /** 编码进度 0..1。 */
  progress: number;
  /** 标注页正在导出带标注视频。 */
  exporting: boolean;
  /** 导出进度 0..1。 */
  exportProgress: number;
}

export interface RecordingReadyEvent {
  mediaId: number;
  format: string;
  width: number;
  height: number;
  fps: number;
  frames: number;
  path: string;
  limitReached: boolean;
}

export interface ScreenshotOcrResult {
  text: string;
  /** 实际使用的引擎："offline"（PP-OCRv6）或 "system"（Windows.Media.Ocr）；二维码模式为 "qr"。 */
  engine: string;
  /** 离线引擎不可用/失败并回退系统 OCR 时的原因。 */
  fallback?: string | null;
  /** 仅二维码模式返回：识别到的二维码内容（去重保序）。 */
  qrCodes?: string[];
}

export interface ScreenshotOcrStatus {
  ready: boolean;
  dir: string;
}

export function recognizeText(pngBase64: string): Promise<ScreenshotOcrResult> {
  return invoke<ScreenshotOcrResult>("screenshot_ocr", { pngBase64 });
}

/** 复用 `screenshot_ocr` 的二维码模式解析图片中的二维码内容（无二维码返回空数组）。 */
export async function scanQrCode(pngBase64: string): Promise<string[]> {
  const result = await invoke<ScreenshotOcrResult>("screenshot_ocr", { pngBase64, mode: "qr" });
  return result.qrCodes ?? [];
}

/** 离线 OCR 环境状态：复用运行组件检测（missing 含 "ocr" 表示未安装）。 */
export async function getOcrStatus(): Promise<ScreenshotOcrStatus> {
  const status = await invoke<{ missing: string[]; installDir: string }>("check_bin_assets");
  const dir = `${status.installDir.replace(/[\\/]+$/, "")}\\ocr`;
  return { ready: !status.missing.includes("ocr"), dir };
}

export function startLongShot(
  monitor: number,
  x: number,
  y: number,
  width: number,
  height: number,
): Promise<void> {
  return invoke("screenshot_longshot_start", { monitor, x, y, width, height });
}

export function getLongShotResult(): Promise<LongShotResult> {
  return invoke<LongShotResult>("screenshot_longshot_result");
}

export function finishLongShot(): Promise<void> {
  return invoke("screenshot_longshot_finish");
}

export function getLongShotStatus(): Promise<LongShotStatus> {
  return invoke<LongShotStatus>("screenshot_longshot_status");
}

export function startRecording(request: {
  monitor: number;
  x: number;
  y: number;
  width: number;
  height: number;
  format: "mp4" | "gif";
  cursor: boolean;
  clickEffect: boolean;
}): Promise<void> {
  return invoke("screenshot_record_start", {
    monitor: request.monitor,
    x: request.x,
    y: request.y,
    width: request.width,
    height: request.height,
    format: request.format,
    cursor: request.cursor,
    clickEffect: request.clickEffect,
  });
}

export function finishRecording(cancel: boolean): Promise<void> {
  return invoke("screenshot_record_finish", { cancel });
}

export function getRecordingStatus(): Promise<RecordingStatus> {
  return invoke<RecordingStatus>("screenshot_record_status");
}

/** 录制编码完成、截图浮层恢复后由后端发送，进入录像标注编辑模式。 */
export function onRecordingReady(handler: (payload: RecordingReadyEvent) => void): Promise<() => void> {
  return listen<RecordingReadyEvent>("screenshot-record-ready", (event) => handler(event.payload));
}

/** 录制取消或失败后由后端发送，浮层恢复原标注状态并显示错误。 */
export function onRecordingFailed(handler: (message: string) => void): Promise<() => void> {
  return listen<string>("screenshot-record-failed", (event) => handler(event.payload));
}
