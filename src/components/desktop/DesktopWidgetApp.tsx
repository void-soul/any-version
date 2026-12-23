import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import DesktopWidgetShell from "./DesktopWidgetShell";
import {
  desktopApi,
  LAYOUT_UPDATED_EVENT,
  type DesktopLayout,
} from "./desktopApi";
import { reportInvokeError } from "../../utils/invokeOrReport";

/** 桌面组件独立窗口入口：读取 `?widget=<id>`，加载布局并随布局变更同步。 */
export default function DesktopWidgetApp() {
  const { t } = useTranslation();
  const widgetId = new URLSearchParams(window.location.search).get("widget") ?? "";
  const [layout, setLayout] = useState<DesktopLayout | null>(null);
  const [error, setError] = useState("");

  const refresh = useCallback(() => {
    desktopApi
      .getLayout()
      .then((next) => {
        setLayout(next);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.widgetApp.getLayout");
      });
  }, []);

  useEffect(() => {
    document.documentElement.classList.add("desktop-widget-window");
    refresh();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen<DesktopLayout>(LAYOUT_UPDATED_EVENT, (event) => {
      if (disposed) return;
      const payload = event.payload;
      if (payload && Array.isArray(payload.widgets)) {
        setLayout(payload);
        setError("");
      } else {
        refresh();
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.widgetApp.listenLayout");
      });
    return () => {
      disposed = true;
      unlisten?.();
      document.documentElement.classList.remove("desktop-widget-window");
    };
  }, [refresh]);

  if (error && !layout) {
    return (
      <div className="flex h-screen w-screen items-center justify-center rounded-panel border border-white/10 bg-[var(--color-surface-panel)] p-3 text-center text-caption text-slate-300">
        {t("desktop.shell.loadFailed")}
      </div>
    );
  }
  if (!layout) return null;
  const widget = layout.widgets.find((item) => item.id === widgetId);
  if (!widget) {
    return (
      <div className="flex h-screen w-screen items-center justify-center rounded-panel border border-white/10 bg-[var(--color-surface-panel)] p-3 text-center text-caption text-slate-300">
        {t("desktop.shell.notFound")}
      </div>
    );
  }
  return <DesktopWidgetShell key={widget.id} widget={widget} layout={layout} />;
}
