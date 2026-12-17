/** 截图历史的展示辅助：时间、体积与来源标签的 i18n key。 */
export function formatHistoryTime(ms: number): string {
  const date = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

export function formatHistoryBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function historySourceKey(
  source: string,
): "screenshot.historySourceCopy" | "screenshot.historySourceSave" | "screenshot.historySourcePin" {
  if (source === "save") return "screenshot.historySourceSave";
  if (source === "pin") return "screenshot.historySourcePin";
  return "screenshot.historySourceCopy";
}
