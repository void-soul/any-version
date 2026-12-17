import { getHistoryBlob } from "./api";

const urlCache = new Map<string, Promise<string>>();

/** 取历史截图的 object URL（同一 id 只请求一次，列表与预览共用）。 */
export function loadHistoryImageUrl(id: string): Promise<string> {
  let pending = urlCache.get(id);
  if (!pending) {
    pending = getHistoryBlob(id).then((blob) => URL.createObjectURL(blob));
    pending.catch(() => {
      urlCache.delete(id);
    });
    urlCache.set(id, pending);
  }
  return pending;
}

/** 历史条目被删除后释放其 object URL。 */
export function forgetHistoryImageUrl(id: string): void {
  const pending = urlCache.get(id);
  urlCache.delete(id);
  if (!pending) return;
  void pending
    .then((url) => URL.revokeObjectURL(url))
    .catch((err) => console.warn("[screenshot] 释放历史缩略图失败", err));
}
