// 桌面组件通用小工具：打开所属模块、复制文本与时间展示。
import { desktopApi } from "./desktopApi";
import { reportInvokeError } from "../../utils/invokeOrReport";

export function openModuleSafely(moduleId: string, context: string, message: string): void {
  desktopApi.openModule(moduleId).catch((err) =>
    reportInvokeError(err, { context, notify: true, message }),
  );
}

export function copyTextSafely(text: string): Promise<void> {
  return navigator.clipboard.writeText(text);
}

/** 毫秒时间戳 → 今天显示 HH:mm，其余显示 MM-DD HH:mm。 */
export function formatMoment(ms: number): string {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return d.toDateString() === now.toDateString()
    ? hm
    : `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${hm}`;
}
