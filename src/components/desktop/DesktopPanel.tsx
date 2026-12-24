import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import {
  Check,
  Eye,
  EyeOff,
  FolderOpen,
  Lock,
  Move,
  Plus,
  RefreshCw,
  Trash2,
  Unlock,
} from "lucide-react";
import { btnPrimary, btnSecondary } from "../shared/Button";
import { toast } from "../shared/Toast";
import { theamedConfirm } from "../shared/ThemedAlert";
import { moduleLabel } from "../../moduleCatalog";
import {
  desktopApi,
  DESKTOP_WIDGET_ERRORS_EVENT,
  DESKTOP_WIDGETS_HIDDEN_EVENT,
  LAYOUT_UPDATED_EVENT,
  type DesktopLayout,
  type DesktopWidget,
  type DesktopWidgetErrors,
  type WidgetKind,
} from "./desktopApi";
import {
  WIDGET_KIND_ORDER,
  WIDGET_META,
  isWidgetAdded,
  isWidgetModuleDisabled,
  resetWidgetPosition,
} from "./widgetMeta";
import DesktopContentMode from "./DesktopContentMode";
import { reportInvokeError } from "../../utils/invokeOrReport";

const ICON_BTN =
  "ui-icon-btn flex h-7 w-7 items-center justify-center text-slate-400 hover:text-slate-100 disabled:opacity-40";

/** 桌面模块页：管理桌面组件窗口、原生桌面图标开关与桌面文件夹入口。 */
export default function DesktopPanel() {
  const { t } = useTranslation();
  const [layout, setLayout] = useState<DesktopLayout | null>(null);
  const [disabledModules, setDisabledModules] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<string | null>(null);

  const loadAppearance = useCallback(() => {
    invoke<{ disabledModules?: string[] }>("get_appearance_config")
      .then((config) => setDisabledModules(config.disabledModules ?? []))
      .catch((err) => reportInvokeError(err, "desktop.panel.appearance"));
  }, []);

  const loadLayout = useCallback(() => {
    desktopApi
      .restoreWidgets()
      .then((next) => {
        setLayout(next);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.panel.restoreWidgets");
      });
  }, []);

  useEffect(() => {
    loadLayout();
    loadAppearance();
    const stops: (() => void)[] = [];
    let disposed = false;
    const register = (stop: () => void) => {
      if (disposed) stop();
      else stops.push(stop);
    };
    listen<DesktopLayout>(LAYOUT_UPDATED_EVENT, (event) => {
      if (disposed || !event.payload || !Array.isArray(event.payload.widgets)) return;
      setLayout(event.payload);
    })
      .then(register)
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.panel.listenLayout");
      });
    listen("appearance-updated", () => loadAppearance())
      .then(register)
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.panel.listenAppearance");
      });
    // 组件窗口部分失败：后端不再整体报错，只广播失败明细 —— 这里说出具体是哪些组件、什么原因。
    listen<DesktopWidgetErrors>(DESKTOP_WIDGET_ERRORS_EVENT, (event) => {
      const payload = event.payload;
      const count = payload?.count ?? payload?.errors?.length ?? 0;
      const first = payload?.errors?.[0] ?? "";
      toast(t("desktop.widgetErrors", { count, first }), "err");
    })
      .then(register)
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.panel.listenWidgetErrors");
      });
    // 双击桌面空白把组件全收起来了：给一句提示 + 恢复入口，别让用户以为组件丢了。
    listen(DESKTOP_WIDGETS_HIDDEN_EVENT, () => {
      toast(t("desktop.widgetsHiddenHint"), "ok");
    })
      .then(register)
      .catch((err) => {
        if (!disposed) reportInvokeError(err, "desktop.panel.listenWidgetsHidden");
      });
    return () => {
      disposed = true;
      stops.forEach((stop) => stop());
    };
  }, [loadLayout, loadAppearance]);

  /** 失败提示要带上后端给出的**真实原因**，别只剩一句「保存失败」。 */
  const failMessage = useCallback(
    (context: string, fallback: string) => (err: unknown) => {
      const raw = err instanceof Error ? err.message : String(err ?? "");
      const detail = raw && raw !== "null" && raw !== "undefined" && raw.length <= 160 ? raw : "";
      reportInvokeError(err, {
        context,
        notify: true,
        message: detail ? `${fallback}：${detail}` : fallback,
      });
    },
    [],
  );

  /** 执行一次布局操作：期间用 `key` 锁住界面，避免连点把「隐藏/显示」来回翻。 */
  const run = (key: string, action: Promise<DesktopLayout>, context: string, fallback: string) => {
    setBusy(key);
    action
      .then((next) => setLayout(next))
      .catch(failMessage(context, fallback))
      .finally(() => setBusy(null));
  };

  const addWidget = (kind: WidgetKind) => {
    if (busy) return;
    run(kind, desktopApi.addWidget(kind), "desktop.panel.addWidget", t("desktop.addFailed"));
  };

  const toggleVisible = (widget: DesktopWidget) => {
    if (busy) return;
    const action = desktopApi.setWidgetVisible(widget.id, !widget.visible);
    run(widget.id, action, "desktop.panel.setVisible", t("desktop.saveFailed"));
  };

  const toggleLocked = (widget: DesktopWidget) => {
    if (busy) return;
    const action = desktopApi.setWidgetLocked(widget.id, !widget.locked);
    run(widget.id, action, "desktop.panel.setLocked", t("desktop.saveFailed"));
  };

  const removeWidget = async (widget: DesktopWidget, title: string) => {
    if (busy) return;
    // 组件内的设置（分组、折叠状态等）随组件一起删除且无法恢复：有设置才需要确认
    if (Object.keys(widget.config ?? {}).length > 0) {
      const ok = await theamedConfirm(t("desktop.removeConfirm", { name: title }), { danger: true });
      if (!ok) return;
    }
    const action = desktopApi.removeWidget(widget.id);
    run(widget.id, action, "desktop.panel.removeWidget", t("desktop.removeFailed"));
  };

  const resetPosition = (widget: DesktopWidget, index: number) => {
    if (busy) return;
    const meta = WIDGET_META[widget.kind];
    const position = resetWidgetPosition(index);
    const action = desktopApi.updateWidgetRect(
      widget.id,
      position.x,
      position.y,
      meta?.defaultWidth ?? widget.width,
      meta?.defaultHeight ?? widget.height,
    );
    run(widget.id, action, "desktop.panel.resetPosition", t("desktop.saveFailed"));
  };

  const setAllVisible = (visible: boolean) => {
    if (busy) return;
    const action = desktopApi.setAllVisible(visible);
    run("all", action, "desktop.panel.setAllVisible", t("desktop.saveFailed"));
  };

  const toggleFeature = () => {
    if (busy) return;
    setBusy("feature");
    desktopApi
      .setFeatureEnabled(!featureEnabled)
      .then((next) => {
        setLayout(next);
        // 关闭总开关会把所有组件窗口收起来：明确告诉用户去哪儿找回来。
        if (featureEnabled) toast(t("desktop.featureOffToast"), "ok");
      })
      .catch(failMessage("desktop.panel.setFeature", t("desktop.saveFailed")))
      .finally(() => setBusy(null));
  };

  const setShowNativeIcons = (show: boolean) => {
    if (busy) return;
    const action = desktopApi.setShowNativeIcons(show);
    run("native-icons", action, "desktop.panel.setShowNativeIcons", t("desktop.saveFailed"));
  };

  const openDesktopDir = () => {
    desktopApi
      .openDesktopDir()
      .catch(failMessage("desktop.panel.openDesktopDir", t("desktop.openDesktopFailed")));
  };

  const widgets = layout?.widgets ?? [];
  const featureEnabled = !!layout?.enabled;
  const hiddenCount = widgets.filter((widget) => !widget.visible).length;

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-title font-semibold text-slate-100">{t("desktop.title")}</h1>
          <p className="mt-1 text-caption text-slate-400">{t("desktop.subtitle")}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            className={btnSecondary}
            disabled={busy === "all" || !featureEnabled || widgets.length === 0}
            onClick={() => setAllVisible(true)}
          >
            <Eye className="mr-1 h-3.5 w-3.5" />
            {t("desktop.showAll")}
          </button>
          <button
            type="button"
            className={btnSecondary}
            disabled={busy === "all" || !featureEnabled || widgets.length === 0}
            onClick={() => setAllVisible(false)}
          >
            <EyeOff className="mr-1 h-3.5 w-3.5" />
            {t("desktop.hideAll")}
          </button>
          <button type="button" className={btnSecondary} onClick={openDesktopDir}>
            <FolderOpen className="mr-1 h-3.5 w-3.5" />
            {t("desktop.openDesktopFolder")}
          </button>
          <button
            type="button"
            className={btnSecondary}
            title={t("desktop.refresh")}
            onClick={() => {
              loadLayout();
              loadAppearance();
            }}
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {error && (
        <div className="ui-note-error rounded-card px-3 py-2 text-caption">{error}</div>
      )}

      {/* 组件「不见了」的自救入口：总开关关着，或有组件处于隐藏状态时明确说出来。 */}
      {!featureEnabled && widgets.length > 0 && (
        <div className="ui-note flex flex-wrap items-center justify-between gap-2 rounded-card px-3 py-2 text-caption">
          <span>{t("desktop.featureOffBanner")}</span>
          <button
            type="button"
            className={btnPrimary}
            disabled={busy === "feature" || !layout}
            onClick={toggleFeature}
          >
            {t("desktop.featureEnable")}
          </button>
        </div>
      )}

      {featureEnabled && hiddenCount > 0 && (
        <div className="ui-note flex flex-wrap items-center justify-between gap-2 rounded-card px-3 py-2 text-caption">
          <span>{t("desktop.hiddenCountHint", { count: hiddenCount })}</span>
          <button
            type="button"
            className={btnSecondary}
            disabled={busy === "all" || widgets.length === 0}
            onClick={() => setAllVisible(true)}
          >
            <Eye className="mr-1 h-3.5 w-3.5" />
            {t("desktop.showAll")}
          </button>
        </div>
      )}

      <section className="ui-card p-3">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-caption font-semibold text-slate-200">
              <span>{t("desktop.featureTitle")}</span>
              <span
                className={`rounded px-1 text-micro ${
                  featureEnabled
                    ? "bg-emerald-500/15 text-emerald-300"
                    : "bg-slate-500/20 text-slate-400"
                }`}
              >
                {featureEnabled ? t("desktop.featureOnTag") : t("desktop.featureOffTag")}
              </span>
            </div>
            <p className="mt-1 text-tiny text-slate-500">
              {featureEnabled ? t("desktop.featureHintOn") : t("desktop.featureHintOff")}
            </p>
          </div>
          <button
            type="button"
            className={featureEnabled ? btnSecondary : btnPrimary}
            disabled={busy === "feature" || !layout}
            onClick={toggleFeature}
          >
            {featureEnabled ? t("desktop.featureDisable") : t("desktop.featureEnable")}
          </button>
        </div>

        <DesktopContentMode
          value={layout ? layout.showNativeIcons : null}
          disabled={!layout || !featureEnabled || !!busy}
          onChange={setShowNativeIcons}
        />
      </section>

      <section className="ui-card p-3">
        <div className="mb-1 text-caption font-semibold text-slate-200">{t("desktop.addTitle")}</div>
        <p className="mb-3 text-tiny text-slate-500">{t("desktop.addHint")}</p>
        <div data-ctx-ignore className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {WIDGET_KIND_ORDER.map((kind) => {
            const meta = WIDGET_META[kind];
            const Icon = meta.icon;
            const kindDisabled = !!meta.moduleId && disabledModules.includes(meta.moduleId);
            const kindAdded = isWidgetAdded(widgets, kind);
            return (
              <button
                key={kind}
                type="button"
                disabled={!featureEnabled || kindDisabled || kindAdded || busy === kind}
                title={
                  !featureEnabled
                    ? t("desktop.featureAddDisabled")
                    : kindDisabled
                      ? t("desktop.disabledHint")
                      : kindAdded
                        ? t("desktop.alreadyAddedHint")
                        : t("desktop.add")
                }
                onClick={() => addWidget(kind)}
                className="flex items-center gap-2 rounded-card border border-white/10 bg-white/[0.02] px-3 py-2 text-left transition-colors hover:border-white/20 hover:bg-white/[0.05] disabled:cursor-not-allowed disabled:opacity-45"
              >
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-200">
                  <Icon className="h-4 w-4" />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-caption font-medium text-slate-200">
                    {t(meta.titleKey)}
                  </span>
                  <span className="block truncate text-tiny text-slate-500">
                    {kindAdded
                      ? t("desktop.alreadyAdded")
                      : kindDisabled
                        ? t("desktop.disabledHint")
                        : meta.moduleId
                          ? moduleLabel(meta.moduleId)
                          : t("desktop.kindContainerHint")}
                  </span>
                </span>
                {kindAdded ? (
                  <Check className="h-4 w-4 shrink-0 text-emerald-400" />
                ) : (
                  <Plus className="h-4 w-4 shrink-0 text-slate-400" />
                )}
              </button>
            );
          })}
        </div>
      </section>

      <section className="ui-card p-3">
        <div className="mb-2 flex items-center justify-between">
          <div className="text-caption font-semibold text-slate-200">
            {t("desktop.widgetsTitle")}
            <span className="ml-1.5 text-slate-500">{widgets.length}</span>
          </div>
        </div>
        {widgets.length === 0 ? (
          <div className="rounded-card border border-dashed border-white/10 px-3 py-6 text-center text-caption text-slate-500">
            {t("desktop.widgetsEmpty")}
          </div>
        ) : (
          <div className="flex flex-col gap-1.5">
            {widgets.map((widget, index) => {
              const meta = WIDGET_META[widget.kind];
              const Icon = meta?.icon;
              const title = meta ? t(meta.titleKey) : widget.kind;
              const moduleDisabled = isWidgetModuleDisabled(widget, disabledModules);
              return (
                <div data-ctx-row
                  key={widget.id}
                  className="flex flex-wrap items-center gap-2 rounded-card border border-white/5 bg-white/[0.02] px-2.5 py-2"
                >
                  <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-200">
                    {Icon ? <Icon className="h-4 w-4" /> : null}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-caption font-medium text-slate-200">{title}</span>
                      {widget.locked && (
                        <span className="rounded bg-amber-500/15 px-1 text-micro text-amber-300">
                          {t("desktop.lockedTag")}
                        </span>
                      )}
                      {!widget.visible && (
                        <span className="rounded bg-slate-500/20 px-1 text-micro text-slate-400">
                          {t("desktop.hidden")}
                        </span>
                      )}
                      {moduleDisabled && (
                        <span className="rounded bg-rose-500/15 px-1 text-micro text-rose-300">
                          {t("desktop.moduleDisabled")}
                        </span>
                      )}
                    </div>
                    <div className="text-micro tabular-nums text-slate-500">
                      {t("desktop.positionLabel")} {widget.x}, {widget.y} · {t("desktop.sizeLabel")}{" "}
                      {widget.width}×{widget.height}
                    </div>
                  </div>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      className={ICON_BTN}
                      disabled={!featureEnabled || busy === widget.id}
                      title={
                        !featureEnabled
                          ? t("desktop.featureAddDisabled")
                          : widget.visible
                            ? t("desktop.hide")
                            : t("desktop.show")
                      }
                      aria-label={widget.visible ? t("desktop.hide") : t("desktop.show")}
                      onClick={() => toggleVisible(widget)}
                    >
                      {widget.visible ? <Eye className="h-3.5 w-3.5" /> : <EyeOff className="h-3.5 w-3.5" />}
                    </button>
                    <button
                      type="button"
                      className={ICON_BTN}
                      disabled={busy === widget.id}
                      title={widget.locked ? t("desktop.unlock") : t("desktop.lock")}
                      aria-label={widget.locked ? t("desktop.unlock") : t("desktop.lock")}
                      onClick={() => toggleLocked(widget)}
                    >
                      {widget.locked ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
                    </button>
                    <button
                      type="button"
                      className={ICON_BTN}
                      disabled={busy === widget.id}
                      title={t("desktop.resetPosition")}
                      aria-label={t("desktop.resetPosition")}
                      onClick={() => resetPosition(widget, index)}
                    >
                      <Move className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      className={`${ICON_BTN} hover:text-rose-300`}
                      disabled={busy === widget.id}
                      title={t("desktop.remove")}
                      aria-label={t("desktop.remove")}
                      onClick={() => void removeWidget(widget, title)}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
