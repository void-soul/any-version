import { useCallback, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { ArrowDownToLine, ArrowUpFromLine, RefreshCw } from "lucide-react";
import { formatBytes } from "../../utils/format";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

interface NetAdapter {
  name: string;
  description: string;
  status: string;
  ipv4: string[];
}

interface TrafficCounter {
  name: string;
  mac: string;
  rx_bytes: number;
  tx_bytes: number;
}

interface TrafficSample {
  ts_ms: number;
  adapters: TrafficCounter[];
}

interface RatePoint {
  rx: number;
  tx: number;
}

interface PortOwner {
  port: string;
  pid: string;
  process_name: string;
  self_owned?: boolean;
}

interface PortStatus {
  port: number;
  free: boolean;
  reserved: boolean;
  protected?: boolean;
  occupied: boolean;
  owner: PortOwner | null;
}

const HISTORY_SIZE = 24;

function sumBytes(sample: TrafficSample): { rx: number; tx: number } {
  let rx = 0;
  let tx = 0;
  for (const adapter of sample.adapters) {
    rx += adapter.rx_bytes;
    tx += adapter.tx_bytes;
  }
  return { rx, tx };
}

function sparklinePoints(values: number[], max: number): string {
  if (values.length === 0) return "";
  if (values.length === 1) return `0,31 100,31`;
  return values
    .map((value, index) => {
      const x = (index / (values.length - 1)) * 100;
      const y = 31 - (Math.min(value, max) / max) * 29;
      return `${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(" ");
}

/** 本地网络小组件：实时上下行速率、流量趋势与活动网卡概览。 */
export default function NetworkWidget() {
  const { t } = useTranslation();
  const [adapters, setAdapters] = useState<NetAdapter[]>([]);
  const [rates, setRates] = useState<RatePoint>({ rx: 0, tx: 0 });
  const [history, setHistory] = useState<RatePoint[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [portInput, setPortInput] = useState("");
  const [portStatus, setPortStatus] = useState<PortStatus | null>(null);
  const [portError, setPortError] = useState("");
  const [portChecking, setPortChecking] = useState(false);
  const prevRef = useRef<{ ts: number; rx: number; tx: number } | null>(null);

  const checkPort = () => {
    const port = Number(portInput.trim());
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      setPortStatus(null);
      setPortError(t("desktop.network.portInvalid"));
      return;
    }
    setPortChecking(true);
    setPortError("");
    invoke<PortStatus>("check_port_status", { portStr: String(port) })
      .then((status) => {
        setPortStatus(status);
        setPortError("");
      })
      .catch((err) => {
        setPortStatus(null);
        setPortError(String(err));
        reportInvokeError(err, "desktop.network.portQuery");
      })
      .finally(() => setPortChecking(false));
  };

  const describePort = (status: PortStatus): { text: string; tone: string } => {
    if (status.occupied) {
      const owner = status.owner;
      const name = owner
        ? `${owner.process_name || t("desktop.network.unknownProcess")}${
            owner.pid ? ` (PID ${owner.pid})` : ""
          }`
        : "";
      return {
        text: name ? t("portscan.occupiedBy", { name }) : t("portscan.occupiedBadge"),
        tone: "text-amber-300",
      };
    }
    if (status.reserved) return { text: t("portscan.reserved"), tone: "text-amber-300" };
    return { text: t("portscan.free"), tone: "text-emerald-300" };
  };

  const refreshAdapters = useCallback(() => {
    invoke<NetAdapter[]>("net_adapters")
      .then((list) => {
        setAdapters(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.network.adapters");
      })
      .finally(() => setLoading(false));
  }, []);

  const refreshTraffic = useCallback(() => {
    invoke<TrafficSample>("net_traffic")
      .then((sample) => {
        const total = sumBytes(sample);
        const prev = prevRef.current;
        prevRef.current = { ts: sample.ts_ms, rx: total.rx, tx: total.tx };
        if (!prev) {
          return;
        }
        const dt = (sample.ts_ms - prev.ts) / 1000;
        if (dt <= 0) return;
        const rx = Math.max(0, (total.rx - prev.rx) / dt);
        const tx = Math.max(0, (total.tx - prev.tx) / dt);
        setRates({ rx, tx });
        setHistory((points) => [...points.slice(-(HISTORY_SIZE - 1)), { rx, tx }]);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.network.traffic");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refreshTraffic, 1500);
  useVisibleInterval(refreshAdapters, 10000);

  const maxRate = Math.max(1, ...history.map((point) => Math.max(point.rx, point.tx)));
  const activeAdapters = adapters.filter((adapter) => {
    const status = adapter.status.toLowerCase();
    return status === "up" || status === "connected" || status === "1";
  });
  const shownAdapters = activeAdapters.length > 0 ? activeAdapters : adapters;

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-3 py-1.5">
        <div className="flex items-center gap-1.5">
          <ArrowDownToLine className="h-3.5 w-3.5 text-sky-400" />
          <span className="text-caption font-semibold tabular-nums text-slate-100">
            {formatBytes(rates.rx, 1)}/s
          </span>
        </div>
        <div className="flex items-center gap-1.5">
          <ArrowUpFromLine className="h-3.5 w-3.5 text-violet-400" />
          <span className="text-caption font-semibold tabular-nums text-slate-100">
            {formatBytes(rates.tx, 1)}/s
          </span>
        </div>
        <div className="ml-auto flex items-center gap-1">
          <button
            type="button"
            title={t("desktop.refresh")}
            aria-label={t("desktop.refresh")}
            onClick={() => {
              refreshAdapters();
              refreshTraffic();
            }}
            className="flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() =>
              openModuleSafely("network", "desktop.network.open", t("desktop.openModuleFailed"))
            }
            className="rounded-ctl px-1.5 h-6 text-tiny text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            {t("desktop.network.open")}
          </button>
        </div>
      </div>

      <div className="shrink-0 rounded-card border border-white/5 bg-white/[0.03] px-2 py-1.5">
        <svg viewBox="0 0 100 32" preserveAspectRatio="none" className="h-9 w-full overflow-visible">
          <polyline
            points={sparklinePoints(history.map((point) => point.rx), maxRate)}
            fill="none"
            stroke="rgb(56 189 248)"
            strokeWidth="1.2"
            vectorEffect="non-scaling-stroke"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <polyline
            points={sparklinePoints(history.map((point) => point.tx), maxRate)}
            fill="none"
            stroke="rgb(167 139 250)"
            strokeWidth="1.2"
            vectorEffect="non-scaling-stroke"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </div>

      <div className="flex shrink-0 items-center gap-1 py-0.5">
        <input
          value={portInput}
          onChange={(event) => setPortInput(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") checkPort();
          }}
          placeholder={t("desktop.network.portPlaceholder")}
          inputMode="numeric"
          aria-label={t("desktop.network.portQuery")}
          className="ui-input h-6 w-16 shrink-0 px-1.5 text-tiny"
        />
        <button
          type="button"
          onClick={checkPort}
          disabled={portChecking}
          className="h-6 shrink-0 rounded-ctl px-1.5 text-tiny text-slate-300 hover:bg-white/10 disabled:opacity-50"
        >
          {portChecking ? t("portscan.checking") : t("desktop.network.portCheck")}
        </button>
        <span
          className={`min-w-0 flex-1 truncate text-tiny ${
            portError
              ? "text-rose-300"
              : portStatus
                ? describePort(portStatus).tone
                : "text-slate-500"
          }`}
          title={
            portError ||
            (portStatus
              ? `${t("portscan.portLabel", { n: portStatus.port })} · ${describePort(portStatus).text}`
              : "")
          }
        >
          {portError || (portStatus ? describePort(portStatus).text : "")}
        </span>
      </div>

      <div className="desktop-widget-scroll mt-0.5 min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && adapters.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.network.loadFailed")}
          </div>
        ) : loading && adapters.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : shownAdapters.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.network.empty")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {shownAdapters.slice(0, 8).map((adapter) => {
              const status = adapter.status.toLowerCase();
              const up = status === "up" || status === "connected" || status === "1";
              return (
                <div
                  key={`${adapter.name}|${adapter.description}`}
                  className="flex items-center gap-2 rounded-ctl px-1.5 py-1"
                  title={adapter.description}
                >
                  <span
                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                      up ? "bg-emerald-400" : "bg-slate-500"
                    }`}
                  />
                  <span className="min-w-0 flex-1 truncate text-caption text-slate-200">
                    {adapter.description || adapter.name}
                  </span>
                  <span className="shrink-0 text-micro tabular-nums text-slate-500">
                    {adapter.ipv4[0] ?? adapter.status}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
