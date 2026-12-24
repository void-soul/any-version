/**
 * 桌面组件 → 主窗口「任务计划」：指定要打开详情的任务。
 *
 * 组件与主窗口是两个 WebView，且主窗口的任务模块可能尚未加载或处于隐藏状态，直接发事件会丢。
 * 因此把请求写进同源共享的 localStorage：模块显示时读取一次，已显示时由 `storage` 事件触发。
 */
const KEY = "tasks.openRequest";
/** 过期请求不再执行，避免很久以后打开模块时突然跳到别的任务。 */
const MAX_AGE_MS = 60_000;

export function parseOpenRequest(raw: string | null, now: number): string | null {
  if (!raw) return null;
  const split = raw.indexOf(":");
  const at = Number(raw.slice(0, split));
  const id = raw.slice(split + 1);
  if (split <= 0 || !id || !Number.isFinite(at) || Math.abs(now - at) > MAX_AGE_MS) return null;
  return id;
}

export function requestOpenTask(id: string): void {
  localStorage.setItem(KEY, `${Date.now()}:${id}`);
}

export function clearOpenRequest(): void {
  localStorage.removeItem(KEY);
}

/** 立即处理未完成的请求，并监听后续请求；返回取消函数。 */
export function onOpenTaskRequest(handler: (id: string) => void): () => void {
  const take = () => {
    const raw = localStorage.getItem(KEY);
    if (!raw) return;
    clearOpenRequest();
    const id = parseOpenRequest(raw, Date.now());
    if (id) handler(id);
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key === KEY && event.newValue) take();
  };
  window.addEventListener("storage", onStorage);
  take();
  return () => window.removeEventListener("storage", onStorage);
}
