import { toast } from "../components/shared/Toast";

/** 同一条错误的最短提示间隔：轮询类调用持续失败时不刷屏。 */
const REPEAT_MS = 30_000;

/**
 * 判断一个未处理的 rejection 是否应该提示用户，返回提示文案；不该提示时返回 null。
 *
 * 后端命令的错误统一是 `Result<_, String>`，到前端就是**字符串** rejection；英文界面下
 * 会被 tauriCore 翻译成带 `rawMessage` 的 Error。其余 Error 来自前端库（Monaco 取消、动画中断等），对用户没有意义，只留在控制台。
 */
export function createUnhandledInvokeFilter(now: () => number = Date.now): (reason: unknown) => string | null {
  const last = new Map<string, number>();
  return (rejection) => {
    const reason = rejection instanceof Error && "rawMessage" in rejection ? rejection.message : rejection;
    if (typeof reason !== "string" || !reason.trim()) return null;
    const at = now();
    const seen = last.get(reason);
    if (seen !== undefined && at - seen < REPEAT_MS) return null;
    for (const [key, time] of last) if (at - time >= REPEAT_MS) last.delete(key);
    last.set(reason, at);
    return reason;
  };
}

/**
 * 兜底：调用方忘了处理的后端错误，至少让用户看到。
 * 否则保存/删除失败时界面毫无反应，用户会以为操作已经成功。
 */
export function installUnhandledInvokeReporter(): void {
  const filter = createUnhandledInvokeFilter();
  window.addEventListener("unhandledrejection", (event) => {
    const message = filter(event.reason);
    if (message) toast(message, "err");
  });
}
