import { useCallback, useEffect, useRef, useState } from "react";
import { scanQrCode } from "./api";

export interface QrScanState {
  codes: string[];
  visible: boolean;
  dismiss: () => void;
}

interface QrScanEntry {
  key: string;
  promise: Promise<string[]>;
}

export const QR_SCAN_DEBOUNCE_MS = 220;

/**
 * 选区确定（框选阶段）后自动解析一次二维码（不阻塞标注与选区调整）。
 * `selectionKey` 变化后防抖再扫描，避免拖动/缩放选区时反复渲染 PNG 与 IPC；
 * 空串表示当前不需要扫描（清空缓存并隐藏提示）；解析失败只记录日志。
 * 同一选区 key 的扫描 Promise 会被复用，避免开发态 StrictMode 重复渲染 PNG 与重复扫描。
 */
export function useQrAutoScan(
  selectionKey: string,
  getPng: () => string | null,
): QrScanState {
  const [codes, setCodes] = useState<string[]>([]);
  const [visible, setVisible] = useState(false);
  const getPngRef = useRef(getPng);
  getPngRef.current = getPng;
  const cacheRef = useRef<QrScanEntry | null>(null);

  useEffect(() => {
    setCodes([]);
    setVisible(false);
    if (!selectionKey) {
      cacheRef.current = null;
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      if (cancelled) return;
      let entry = cacheRef.current;
      if (!entry || entry.key !== selectionKey) {
        let png: string | null;
        try {
          png = getPngRef.current();
        } catch (err) {
          console.warn("[screenshot] 生成二维码扫描图失败", err);
          return;
        }
        if (!png) return;
        entry = { key: selectionKey, promise: scanQrCode(png) };
        cacheRef.current = entry;
      }
      const current = entry;
      void current.promise
        .then((found) => {
          if (cancelled || found.length === 0) return;
          setCodes(found);
          setVisible(true);
        })
        .catch((err) => {
          if (cacheRef.current === current) cacheRef.current = null;
          console.warn("[screenshot] 二维码解析失败", err);
        });
    }, QR_SCAN_DEBOUNCE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [selectionKey]);

  const dismiss = useCallback(() => setVisible(false), []);
  return { codes, visible, dismiss };
}
