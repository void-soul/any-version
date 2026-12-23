import { useEffect, useRef } from "react";

/**
 * 「按 key 只加载一次」的数据加载，专治 <Activity> 保活页面丢失未保存编辑。
 *
 * App 用 <Activity> 保活模块：切走时 Effects 被销毁、state 保留；切回时 Effects
 * **全部重跑**。如果 effect 会把后端数据写进可编辑的 state，用户改了一半切去别的
 * 模块再回来，修改就被静默覆盖。这里记住「哪个 key 已经加载成功」，切回时直接跳过。
 *
 * 同时解决快速切换的竞态：key 变化或卸载后 `isCurrent()` 返回 false，
 * 先发出、后返回的旧请求不应再写 state。
 *
 * - key 为 null：没有要加载的对象（如弹窗关闭），并清除记录，下次打开会重新加载；
 * - load 返回 false 或抛错：视为失败，不记录，切回时会重试。
 */
export type KeyedLoad = (isCurrent: () => boolean) => Promise<boolean | void>;

/** 与 React 无关的核心，便于单测。返回值是清理函数。 */
export function createKeyedLoader(): (key: string | null, load: KeyedLoad) => (() => void) | undefined {
  let loadedKey: string | null = null;
  return (key, load) => {
    if (key !== null && key === loadedKey) return undefined;
    loadedKey = null;
    if (key === null) return undefined;
    let current = true;
    void load(() => current).then((ok) => {
      if (current && ok !== false) loadedKey = key;
    });
    return () => { current = false; };
  };
}

export function useKeyedLoad(key: string | null, load: KeyedLoad): void {
  const loaderRef = useRef<ReturnType<typeof createKeyedLoader> | null>(null);
  loaderRef.current ??= createKeyedLoader();
  const loadRef = useRef(load);
  loadRef.current = load;
  useEffect(() => loaderRef.current!(key, (isCurrent) => loadRef.current(isCurrent)), [key]);
}
