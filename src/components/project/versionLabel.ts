/**
 * 版本号展示口径。
 *
 * 官方版本号**可能自带 `v` 前缀**（nRF Connect SDK 的索引里就是 `"key": "v3.4.3"`，
 * 版本目录名也是 `v3.4.3`），之前界面在版本号前面又硬拼了一个 `v`，
 * 于是显示成 `vv3.4.3`。这里统一成一条规则：**已经有 v 就不再补，没有才补**。
 */

/** 版本号是否已经带 `v` 前缀（只认 `v` + 数字，避免把 `vim` 之类当成版本号）。 */
function hasVPrefix(version: string): boolean {
  return /^v\d/i.test(version);
}

/**
 * 把版本号格式化成展示用的一行文本。
 *
 * - `v3.4.3` → `v3.4.3`（已带前缀，不重复加）
 * - `3.4.3`  → `v3.4.3`（补一个）
 * - `v3.4.3 (LTS)` → 原样
 * - 空值 → 空字符串
 */
export function formatVersionLabel(version: string | null | undefined): string {
  const raw = (version ?? "").trim();
  if (!raw) return "";
  return hasVPrefix(raw) ? raw : `v${raw}`;
}
