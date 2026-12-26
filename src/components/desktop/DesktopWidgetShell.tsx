import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { ExternalLink, Lock, Unlock, X } from "lucide-react";
import {
  desktopApi,
  type DesktopLayout,
  type DesktopWidget,
  type ScreenBounds,
} from "./desktopApi";
import { moduleLabel } from "../../moduleCatalog";
import { WIDGET_META, isWidgetModuleDisabled, moduleOfWidget } from "./widgetMeta";
import { WIDGET_COMPONENTS } from "./registry";
import { SNAP_THRESHOLD, snapWidgetMove } from "./widgetSnap";
import { useContextMenuEntries } from "../shared/contextMenu";
import { reportInvokeError } from "../../utils/invokeOrReport";

const BUTTON_CLASS =
  "flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 transition-colors hover:bg-white/10 hover:text-slate-200";

interface WidgetRectState {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface DragState {
  mode: "move" | "resize";
  pointerId: number;
  startScreenX: number;
  startScreenY: number;
  scale: number;
  start: WidgetRectState;
  current: WidgetRectState;
}

function sameRect(a: WidgetRectState, b: WidgetRectState) {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

/** 桌面组件统一外壳：标题区拖拽、锁定/隐藏/打开所属模块、右下角缩放手柄与模块禁用态。 */
export default function DesktopWidgetShell({
  widget,
  layout,
}: {
  widget: DesktopWidget;
  layout: DesktopLayout;
}) {
  const { t } = useTranslation();
  const meta = WIDGET_META[widget.kind];
  const [disabledModules, setDisabledModules] = useState<string[]>([]);
  const [screenBounds, setScreenBounds] = useState<ScreenBounds | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const frameRef = useRef<number | null>(null);
  const previewTargetRef = useRef<WidgetRectState | null>(null);
  const previewBusyRef = useRef(false);
  const previewPromiseRef = useRef<Promise<unknown> | null>(null);

  const ownerModule = moduleOfWidget(widget);
  const moduleDisabled = isWidgetModuleDisabled(widget, disabledModules);

  const refreshDisabled = useCallback(() => {
    invoke<{ disabledModules?: string[] }>("get_appearance_config")
      .then((config) => setDisabledModules(config.disabledModules ?? []))
      .catch((err) => reportInvokeError(err, "desktop.shell.appearance"));
  }, []);

  useEffect(() => {
    refreshDisabled();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen("appearance-updated", () => refreshDisabled())
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.shell.listenAppearance");
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [refreshDisabled]);

  const refreshBounds = useCallback(() => {
    desktopApi
      .getScreenBounds()
      .then((bounds) => setScreenBounds(bounds))
      .catch((err) => reportInvokeError(err, "desktop.shell.screenBounds"));
  }, []);

  useEffect(() => refreshBounds(), [
    refreshBounds,
    widget.x,
    widget.y,
    widget.width,
    widget.height,
    layout,
  ]);

  useEffect(
    () => () => {
      if (frameRef.current != null) window.cancelAnimationFrame(frameRef.current);
    },
    [],
  );

  // 实时预览拖拽/缩放：单帧合并 + 串行发送，避免子窗口位置乱序跳动。
  const flushPreview = () => {
    if (previewBusyRef.current) return;
    const rect = previewTargetRef.current;
    if (!rect) return;
    previewTargetRef.current = null;
    previewBusyRef.current = true;
    const promise = desktopApi
      .previewWidgetRect(widget.id, widget.kind, rect.x, rect.y, rect.width, rect.height)
      .catch((err) => reportInvokeError(err, "desktop.shell.previewRect"))
      .finally(() => {
        previewBusyRef.current = false;
        previewPromiseRef.current = null;
        if (previewTargetRef.current && dragRef.current) flushPreview();
      });
    previewPromiseRef.current = promise;
  };

  /** 等在途预览全部落定，保证之后的定位不会被迟到的预览盖掉。 */
  const settlePreview = async () => {
    while (previewPromiseRef.current) await previewPromiseRef.current;
  };

  /** 预览只移动窗口、不写布局：取消或保存失败时必须把窗口放回原位，否则位置与布局不一致。 */
  const revertDrag = async ({ start, current }: DragState) => {
    await settlePreview();
    if (sameRect(start, current) || dragRef.current) return;
    await desktopApi
      .previewWidgetRect(widget.id, widget.kind, start.x, start.y, start.width, start.height)
      .catch((err) => reportInvokeError(err, "desktop.shell.revertRect"));
  };

  const commitDrag = async (drag: DragState) => {
    await settlePreview();
    if (sameRect(drag.start, drag.current)) return;
    try {
      await desktopApi.updateWidgetRect(
        widget.id,
        drag.current.x,
        drag.current.y,
        drag.current.width,
        drag.current.height,
      );
    } catch (err) {
      reportInvokeError(err, {
        context: "desktop.shell.saveRect",
        notify: true,
        message: t("desktop.saveFailed"),
      });
      await revertDrag(drag);
    }
  };

  const beginDrag = (mode: "move" | "resize", event: React.PointerEvent<HTMLDivElement>) => {
    if (widget.locked || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    // 组件窗口长期常驻，分辨率/任务栏可能已变：每次拖动都取最新工作区供吸附用
    if (mode === "move") refreshBounds();
    const rect: WidgetRectState = {
      x: widget.x,
      y: widget.y,
      width: widget.width,
      height: widget.height,
    };
    dragRef.current = {
      mode,
      pointerId: event.pointerId,
      startScreenX: event.screenX,
      startScreenY: event.screenY,
      scale: window.devicePixelRatio || 1,
      start: rect,
      current: rect,
    };
  };

  const onDragPointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const dx = Math.round((event.screenX - drag.startScreenX) * drag.scale);
    const dy = Math.round((event.screenY - drag.startScreenY) * drag.scale);
    let next: WidgetRectState;
    if (drag.mode === "move") {
      const raw = { ...drag.start, x: drag.start.x + dx, y: drag.start.y + dy };
      const others = layout.widgets.filter((item) => item.id !== widget.id && item.visible);
      const snapped = snapWidgetMove(raw, others, screenBounds, SNAP_THRESHOLD * drag.scale);
      next = { ...raw, x: snapped.x, y: snapped.y };
    } else {
      const minWidth = meta?.minWidth ?? 200;
      const minHeight = meta?.minHeight ?? 140;
      next = {
        ...drag.start,
        width: Math.max(minWidth, drag.start.width + dx),
        height: Math.max(minHeight, drag.start.height + dy),
      };
    }
    drag.current = next;
    previewTargetRef.current = next;
    if (frameRef.current == null) {
      frameRef.current = window.requestAnimationFrame(() => {
        frameRef.current = null;
        flushPreview();
      });
    }
  };

  const endDrag = (event: React.PointerEvent<HTMLDivElement>, commit: boolean) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    dragRef.current = null;
    previewTargetRef.current = null;
    if (frameRef.current != null) {
      window.cancelAnimationFrame(frameRef.current);
      frameRef.current = null;
    }
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    void (commit ? commitDrag(drag) : revertDrag(drag));
  };

  const onTitlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).closest("button")) return;
    beginDrag("move", event);
  };

  const onResizePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    beginDrag("resize", event);
  };

  const hideWidget = () => {
    desktopApi.setWidgetVisible(widget.id, false).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.shell.hide",
        notify: true,
        message: t("desktop.saveFailed"),
      }),
    );
  };

  const toggleLock = () => {
    desktopApi.setWidgetLocked(widget.id, !widget.locked).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.shell.lock",
        notify: true,
        message: t("desktop.saveFailed"),
      }),
    );
  };

  useContextMenuEntries(() => [
    {
      label: t("desktop.showNativeIcons"),
      checked: layout.showNativeIcons,
      run: () => {
        desktopApi.setShowNativeIcons(!layout.showNativeIcons).catch((err) =>
          reportInvokeError(err, {
            context: "desktop.shell.showNativeIcons",
            notify: true,
            message: t("desktop.saveFailed"),
          }),
        );
      },
    },
  ]);

  const openModule = () => {
    if (!ownerModule) return;
    desktopApi.openModule(ownerModule).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.shell.openModule",
        notify: true,
        message: t("desktop.openModuleFailed"),
      }),
    );
  };

  const onTitleDoubleClick = (event: React.MouseEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).closest("button")) return;
    if (!ownerModule || moduleDisabled) return;
    openModule();
  };

  const title = meta ? t(meta.titleKey) : widget.kind;
  const Icon = meta?.icon;
  const WidgetComponent = WIDGET_COMPONENTS[widget.kind];

  return (
    <div className="relative flex h-screen w-screen flex-col overflow-hidden rounded-none border border-white/10 bg-[var(--color-surface-panel)] font-sans text-slate-200">
      <div
        onPointerDown={onTitlePointerDown}
        onPointerMove={onDragPointerMove}
        onPointerUp={(event) => endDrag(event, true)}
        onPointerCancel={(event) => endDrag(event, false)}
        onDoubleClick={onTitleDoubleClick}
        className={`flex h-9 shrink-0 select-none items-center gap-1.5 border-b border-white/5 px-2.5 ${
          widget.locked ? "cursor-default" : "cursor-grab active:cursor-grabbing"
        }`}
      >
        {Icon && (
          <Icon className="h-3.5 w-3.5 shrink-0 text-[var(--module-accent,#ff2d95)]" />
        )}
        <span
          className="min-w-0 flex-1 truncate text-caption font-semibold text-slate-200"
          title={ownerModule ? `${title} · ${t("desktop.shell.openModuleHint")}` : title}
        >
          {title}
        </span>
        {ownerModule && (
          <button
            type="button"
            title={t("desktop.shell.openModule")}
            aria-label={t("desktop.shell.openModule")}
            onClick={openModule}
            className={BUTTON_CLASS}
          >
            <ExternalLink className="h-3.5 w-3.5" />
          </button>
        )}
        <button
          type="button"
          title={widget.locked ? t("desktop.shell.unlock") : t("desktop.shell.lock")}
          aria-label={widget.locked ? t("desktop.shell.unlock") : t("desktop.shell.lock")}
          onClick={toggleLock}
          className={`${BUTTON_CLASS} ${widget.locked ? "text-amber-300" : ""}`}
        >
          {widget.locked ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
        </button>
        <button
          type="button"
          title={t("desktop.shell.hide")}
          aria-label={t("desktop.shell.hide")}
          onClick={hideWidget}
          className={BUTTON_CLASS}
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="relative min-h-0 flex-1 overflow-hidden">
        {!WidgetComponent ? (
          <div className="flex h-full items-center justify-center px-3 text-caption text-slate-500">
            {t("desktop.shell.unavailable")}
          </div>
        ) : moduleDisabled && ownerModule ? (
          <div className="flex h-full flex-col items-center justify-center gap-1.5 px-4 text-center">
            <span className="text-caption font-semibold text-slate-300">
              {t("desktop.shell.moduleDisabled")}
            </span>
            <span className="text-tiny text-slate-500">
              {t("desktop.shell.moduleDisabledHint", { module: moduleLabel(ownerModule) })}
            </span>
          </div>
        ) : (
          <WidgetComponent widget={widget} layout={layout} />
        )}
      </div>

      {!widget.locked && (
        <div
          role="presentation"
          onPointerDown={onResizePointerDown}
          onPointerMove={onDragPointerMove}
          onPointerUp={(event) => endDrag(event, true)}
          onPointerCancel={(event) => endDrag(event, false)}
          className="absolute bottom-0 right-0 z-20 h-5 w-5 cursor-nwse-resize"
          title={t("desktop.shell.resizeHint")}
        >
          <span className="pointer-events-none absolute bottom-1 right-1 h-2 w-2 border-b-2 border-r-2 border-white/25" />
        </div>
      )}
    </div>
  );
}
