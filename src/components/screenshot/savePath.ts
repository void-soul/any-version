// 截图保存路径工具：默认保存目录、另存为默认文件名与父目录解析（纯函数，便于单测）。

/** 默认保存目录名（位于数据目录下，与 Rust `image_io::DEFAULT_SAVE_DIR_NAME` 保持一致）。 */
export const DEFAULT_SAVE_DIR_NAME = "Screenshots";

/** 拼接目录与文件名（Windows 路径风格，去掉目录尾部多余的分隔符）。 */
export function joinPath(dir: string, name: string): string {
  const base = dir.trim().replace(/[\\/]+$/, "");
  return base ? `${base}\\${name}` : name;
}

/** 默认保存目录：`<data_dir>/Screenshots`。 */
export function defaultScreenshotDir(dataDir: string): string {
  return joinPath(dataDir, DEFAULT_SAVE_DIR_NAME);
}

/** 另存为对话框的默认文件名：`Screenshot_yyyy-MM-dd_HH-mm-ss.png`。 */
export function defaultScreenshotFileName(date: Date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  const day = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
  const time = `${pad(date.getHours())}-${pad(date.getMinutes())}-${pad(date.getSeconds())}`;
  return `Screenshot_${day}_${time}.png`;
}

/** 取文件所在目录；没有目录部分时返回空串。 */
export function parentDirectoryOf(path: string): string {
  const trimmed = path.trim();
  const index = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return index > 0 ? trimmed.slice(0, index) : "";
}
