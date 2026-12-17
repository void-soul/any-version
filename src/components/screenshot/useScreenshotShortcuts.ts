import { useEffect, useState } from "react";
import { loadAppSettings } from "../../services/appSettings";
import type { ShortcutOverrides } from "./screenshotShortcuts";

// 截图浮层是独立窗口：每个窗口按需读一次设置并缓存，避免浮层里多个组件重复请求。
let cached: ShortcutOverrides | null = null;
let pending: Promise<ShortcutOverrides> | null = null;

function loadOverrides(): Promise<ShortcutOverrides> {
  if (cached) return Promise.resolve(cached);
  if (!pending) {
    pending = loadAppSettings()
      .then((settings) => {
        cached = settings.screenshotShortcuts ?? {};
        return cached;
      })
      .catch((err) => {
        pending = null;
        throw err;
      });
  }
  return pending;
}

/** 测试/热更新用：清空本窗口的快捷键覆盖缓存。 */
export function resetScreenshotShortcutCache(): void {
  cached = null;
  pending = null;
}

/** 读取用户自定义的截图模块内快捷键覆盖表（读取失败时回退默认键位）。 */
export function useScreenshotShortcutOverrides(): ShortcutOverrides {
  const [overrides, setOverrides] = useState<ShortcutOverrides>(() => cached ?? {});
  useEffect(() => {
    let alive = true;
    loadOverrides()
      .then((value) => {
        if (alive) setOverrides(value);
      })
      .catch((err) => {
        console.error("[screenshot] 读取截图模块快捷键失败", err);
      });
    return () => {
      alive = false;
    };
  }, []);
  return overrides;
}
