import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, ChevronRight, RefreshCw, X } from "lucide-react";
import {
  FAKE_GROUP_TYPE,
  changeProxy,
  getMixedGroups,
  lastDelay,
  type IMihomoMixedGroup,
} from "../SystemTools/mihomo/ctrl";
import { mihomoApi } from "../SystemTools/mihomoApi";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

function delayClass(delay: number) {
  if (delay <= 0) return "text-slate-500";
  if (delay < 300) return "text-emerald-400";
  if (delay < 800) return "text-amber-300";
  return "text-rose-400";
}

/** 桌面代理小组件内的策略组与节点切换面板（就地浮层展开，不撑高桌面组件）。 */
export default function MihomoNodeGroups({ running }: { running: boolean }) {
  const { t } = useTranslation();
  const [groups, setGroups] = useState<IMihomoMixedGroup[]>([]);
  const [loading, setLoading] = useState(false);
  const [openGroup, setOpenGroup] = useState<string | null>(null);
  const [switching, setSwitching] = useState<string | null>(null);
  const [error, setError] = useState("");
  const pinnedRef = useRef<Record<string, { name: string; until: number }>>({});
  const mountedRef = useRef(true);

  useEffect(
    () => () => {
      mountedRef.current = false;
    },
    [],
  );

  const loadGroups = useCallback(async (silent = true) => {
    if (!silent) setLoading(true);
    try {
      const list = (await getMixedGroups()).filter((g) => g.type !== FAKE_GROUP_TYPE);
      if (!mountedRef.current) return;
      const now = Date.now();
      setGroups(
        list.map((g) => {
          const pin = pinnedRef.current[g.name];
          if (pin && now < pin.until && g.now !== pin.name) {
            return { ...g, now: pin.name };
          }
          if (pin) delete pinnedRef.current[g.name];
          return g;
        }),
      );
      setError("");
    } catch (err) {
      if (!mountedRef.current) return;
      if (!silent) setError(String(err));
    } finally {
      if (mountedRef.current && !silent) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (running) {
      void loadGroups(false);
    } else {
      setGroups([]);
      setOpenGroup(null);
      setError("");
    }
  }, [running, loadGroups]);

  useVisibleInterval(() => {
    if (running) void loadGroups(true);
  }, 8000);

  useEffect(() => {
    if (!openGroup) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpenGroup(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openGroup]);

  const selectNode = async (group: IMihomoMixedGroup, proxyName: string) => {
    if (switching || group.now === proxyName) {
      if (group.now === proxyName) setOpenGroup(null);
      return;
    }
    const prevNow = group.now;
    pinnedRef.current[group.name] = { name: proxyName, until: Date.now() + 3000 };
    setSwitching(group.name);
    setGroups((gs) => gs.map((g) => (g.name === group.name ? { ...g, now: proxyName } : g)));
    try {
      await changeProxy(group.name, proxyName);
      setOpenGroup(null);
      try {
        await mihomoApi.selectProxy(proxyName);
      } catch (err) {
        reportInvokeError(err, "desktop.mihomo.selectPrimaryProxy");
      }
      setError("");
    } catch (err) {
      delete pinnedRef.current[group.name];
      setGroups((gs) => gs.map((g) => (g.name === group.name ? { ...g, now: prevNow } : g)));
      setError(`${t("desktop.mihomo.switchNodeFailed")}: ${String(err).replace(/^Error:\s*/, "")}`);
      reportInvokeError(err, { context: "desktop.mihomo.changeProxy", notify: true, message: t("desktop.mihomo.switchNodeFailed") });
    } finally {
      if (mountedRef.current) setSwitching(null);
    }
  };

  const activeGroup = groups.find((g) => g.name === openGroup) || null;

  return (
    <div className="relative flex min-h-0 flex-1 flex-col rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
      <div className="mb-1 flex shrink-0 items-center justify-between gap-2">
        <span className="text-micro text-slate-500">{t("desktop.mihomo.nodes")}</span>
        {running && (
          <button
            type="button"
            onClick={() => loadGroups(false)}
            title={t("desktop.refresh")}
            aria-label={t("desktop.refresh")}
            className="flex h-4 w-4 items-center justify-center text-slate-500 hover:text-slate-300"
          >
            <RefreshCw className={`h-3 w-3 ${loading ? "animate-spin" : ""}`} />
          </button>
        )}
      </div>

      {!running ? (
        <div className="flex flex-1 items-center text-micro text-slate-500">
          {t("desktop.mihomo.nodesStartHint")}
        </div>
      ) : groups.length === 0 ? (
        <div className="flex flex-1 items-center text-micro text-slate-500">
          {error ? (
            <span className="truncate text-amber-300" title={error}>{t("desktop.mihomo.nodesLoadFailed")}</span>
          ) : (
            t("desktop.mihomo.nodesEmpty")
          )}
        </div>
      ) : (
        <div className="min-h-0 flex-1 space-y-0.5 overflow-y-auto pr-0.5">
          {groups.map((g) => {
            const expanded = openGroup === g.name;
            return (
              <button
                key={g.name}
                type="button"
                disabled={switching === g.name}
                onClick={() => setOpenGroup(expanded ? null : g.name)}
                className={`flex h-6 w-full items-center gap-1.5 rounded-ctl px-1.5 text-left text-tiny transition-colors ${
                  expanded ? "bg-white/10 text-slate-100" : "text-slate-300 hover:bg-white/5"
                }`}
              >
                <ChevronRight className={`h-3 w-3 shrink-0 text-slate-500 transition-transform ${expanded ? "rotate-90" : ""}`} />
                <span className="max-w-[45%] shrink-0 truncate" title={g.name}>{g.name}</span>
                <span className="min-w-0 flex-1 truncate text-right text-slate-400" title={g.now}>
                  {switching === g.name ? "…" : g.now}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {error && running && groups.length > 0 && (
        <div className="mt-0.5 shrink-0 truncate text-micro text-rose-300" title={error}>
          {error}
        </div>
      )}

      {activeGroup && (
        <div className="absolute inset-0 z-10 flex flex-col overflow-hidden rounded-card border border-white/15 bg-[var(--color-surface-panel,#151a29)] shadow-xl">
          <div className="flex h-8 shrink-0 items-center gap-2 border-b border-white/10 px-2">
            <span className="min-w-0 flex-1 truncate text-caption font-semibold text-slate-100" title={activeGroup.name}>
              {activeGroup.name}
            </span>
            <span className="shrink-0 text-micro text-slate-500">
              {t("desktop.mihomo.nodeCount", { count: activeGroup.all.length })}
            </span>
            <button
              type="button"
              onClick={() => setOpenGroup(null)}
              title={t("desktop.mihomo.close")}
              aria-label={t("desktop.mihomo.close")}
              className="flex h-5 w-5 items-center justify-center rounded text-slate-400 hover:bg-white/10 hover:text-slate-100"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
          <div className="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-1">
            {activeGroup.all.map((p) => {
              const selected = p.name === activeGroup.now;
              const delay = lastDelay(p);
              return (
                <button
                  key={p.name}
                  type="button"
                  disabled={!!switching}
                  onClick={() => selectNode(activeGroup, p.name)}
                  className={`flex h-7 w-full items-center gap-1.5 rounded-ctl px-2 text-left text-tiny transition-colors disabled:opacity-60 ${
                    selected
                      ? "bg-[var(--module-accent,#ff2d95)]/20 text-white"
                      : "text-slate-300 hover:bg-white/10"
                  }`}
                >
                  <span className="min-w-0 flex-1 truncate" title={p.name}>{p.name}</span>
                  {delay !== -1 && (
                    <span className={`shrink-0 text-micro tabular-nums ${delayClass(delay)}`}>{delay}ms</span>
                  )}
                  {selected && <Check className="h-3 w-3 shrink-0 text-[var(--module-accent,#ff2d95)]" />}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
