import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Play, RefreshCw, Square } from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";
import MihomoNodeGroups from "./MihomoNodeGroups";

const MODES = ["rule", "global", "direct"] as const;
const MODE_LABEL_KEY: Record<string, string> = {
  rule: "desktop.mihomo.modeRule",
  global: "desktop.mihomo.modeGlobal",
  direct: "desktop.mihomo.modeDirect",
};

interface MihomoState {
  installed: boolean;
  core_version: string | null;
  running: boolean;
  controller_port: number;
  warnings: string[];
}

/** 代理小组件：显示内核状态与模式，支持启停、切换出站模式与系统代理开关。 */
export default function MihomoWidget() {
  const { t } = useTranslation();
  const [state, setState] = useState<MihomoState | null>(null);
  const [mode, setMode] = useState("rule");
  const [sysProxy, setSysProxy] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(() => {
    Promise.all([
      invoke<MihomoState>("mihomo_get_state"),
      invoke<{ mode?: string }>("mihomo_get_controled_config"),
      invoke<{ enable?: boolean }>("mihomo_get_sys_proxy"),
    ])
      .then(([nextState, config, proxy]) => {
        setState(nextState);
        setMode(config?.mode || "rule");
        setSysProxy(!!proxy?.enable);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.mihomo.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 4000);

  const toggleCore = () => {
    if (busy || !state) return;
    setBusy(true);
    const command = state.running ? "mihomo_stop" : "mihomo_start";
    invoke(command)
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.mihomo.${command}`,
          notify: true,
          message: state.running
            ? t("desktop.mihomo.stopFailed")
            : t("desktop.mihomo.startFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const changeMode = (next: string) => {
    if (busy || !state?.running || next === mode) return;
    setBusy(true);
    invoke("mihomo_patch_controled_config", { patch: { mode: next } })
      .then(() => invoke("mihomo_set_mode", { mode: next }))
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.mihomo.setMode",
          notify: true,
          message: t("desktop.mihomo.modeFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const toggleSysProxy = () => {
    if (busy) return;
    setBusy(true);
    invoke("mihomo_set_sys_proxy", { enable: !sysProxy })
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.mihomo.setSysProxy",
          notify: true,
          message: t("desktop.mihomo.sysProxyFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  if (error && !state) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 text-caption text-slate-400">
        <span>{t("desktop.mihomo.loadFailed")}</span>
        <button type="button" onClick={refresh} className="ui-btn h-6 px-2 text-tiny">
          {t("desktop.refresh")}
        </button>
      </div>
    );
  }

  const running = !!state?.running;
  const installed = state?.installed ?? true;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span
          className={`h-2 w-2 shrink-0 rounded-full ${
            !installed ? "bg-slate-500" : running ? "bg-emerald-400" : "bg-slate-500"
          }`}
        />
        <span className="text-caption font-semibold text-slate-200">
          {!installed
            ? t("desktop.mihomo.notInstalled")
            : running
              ? t("desktop.mihomo.running")
              : t("desktop.mihomo.stopped")}
        </span>
        {state?.core_version && (
          <span className="truncate text-tiny text-slate-500">v{state.core_version}</span>
        )}
        {running && state?.controller_port ? (
          <span className="text-tiny tabular-nums text-slate-500">:{state.controller_port}</span>
        ) : null}
        <div className="ml-auto flex items-center gap-1">
          <button
            type="button"
            title={t("desktop.refresh")}
            aria-label={t("desktop.refresh")}
            onClick={refresh}
            className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={busy || !installed || loading}
            onClick={toggleCore}
            className={`flex h-6 items-center gap-1 rounded-ctl px-2 text-tiny transition-colors disabled:opacity-40 ${
              running
                ? "bg-rose-500/15 text-rose-300 hover:bg-rose-500/25"
                : "bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25"
            }`}
          >
            {running ? <Square className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            {running ? t("desktop.mihomo.stop") : t("desktop.mihomo.start")}
          </button>
        </div>
      </div>

      {state?.warnings && state.warnings.length > 0 && (
        <div className="shrink-0 truncate text-tiny text-amber-300" title={state.warnings.join("\n")}>
          {state.warnings[0]}
        </div>
      )}

      {installed ? (
        <>
          <div className="flex shrink-0 items-center gap-2 rounded-card border border-white/5 bg-white/[0.03] px-2 py-1">
            <span className="shrink-0 text-micro text-slate-500">{t("desktop.mihomo.mode")}</span>
            <div className="grid min-w-0 flex-1 grid-cols-3 gap-1">
              {MODES.map((value) => (
                <button
                  key={value}
                  type="button"
                  disabled={busy || !running || loading}
                  aria-pressed={mode === value}
                  onClick={() => changeMode(value)}
                  className={`h-5 rounded-ctl text-tiny transition-colors disabled:opacity-40 ${
                    mode === value
                      ? "bg-[var(--module-accent,#ff2d95)] text-white"
                      : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
                  }`}
                >
                  {t(MODE_LABEL_KEY[value])}
                </button>
              ))}
            </div>
          </div>
          <MihomoNodeGroups running={running} />
          <div className="flex shrink-0 items-center gap-2 rounded-card border border-white/5 bg-white/[0.03] px-2 py-1">
            <span className="text-caption text-slate-200">{t("desktop.mihomo.sysProxy")}</span>
            <span className="min-w-0 flex-1 truncate text-micro text-slate-500">
              {sysProxy ? t("desktop.mihomo.sysProxyOn") : t("desktop.mihomo.sysProxyOff")}
            </span>
            <button
              type="button"
              role="switch"
              aria-checked={sysProxy}
              aria-label={t("desktop.mihomo.sysProxy")}
              disabled={busy || loading}
              onClick={toggleSysProxy}
              className={`relative inline-flex h-4 w-8 shrink-0 items-center rounded-full transition-colors disabled:opacity-40 ${
                sysProxy ? "bg-[var(--module-accent,#ff2d95)]" : "bg-white/15"
              }`}
            >
              <span
                className={`inline-block h-3 w-3 rounded-full bg-white shadow-sm transition-transform ${
                  sysProxy ? "translate-x-4" : "translate-x-0.5"
                }`}
              />
            </button>
            <button
              type="button"
              onClick={() =>
                openModuleSafely("mihomo", "desktop.mihomo.open", t("desktop.openModuleFailed"))
              }
              className="shrink-0 rounded-ctl px-1.5 h-5 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
            >
              {t("desktop.mihomo.openShort")}
            </button>
          </div>
        </>
      ) : (
        <div className="flex flex-1 items-center justify-center text-caption text-slate-500">
          {t("desktop.mihomo.notInstalledHint")}
        </div>
      )}
    </div>
  );
}
