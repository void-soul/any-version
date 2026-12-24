import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import {
  Search, Trash2, ShieldAlert, ShieldCheck, CheckCircle,
  AlertTriangle, Cpu, List
} from "lucide-react";
import { ConfirmDialogHost, type ConfirmRequest } from "./shared/ConfirmDialog";

interface PortOwner {
  port: string;
  pid: string;
  process_name: string;
}

interface PortStatus {
  port: number;
  free: boolean;
  /** 落在系统动态保留段内：真的绑不上 */
  reserved: boolean;
  /** 已加入管理员排除段：系统不会再抢，但应用仍可显式绑定 */
  protected: boolean;
  occupied: boolean;
  owner: PortOwner | null;
}

interface ReservedRange {
  start: number;
  end: number;
  process: string;
  /** 系统动态保留（Hyper-V / WSL 运行时占用）：不是用户加的段，删除通常被拒绝 */
  managed?: boolean;
}

interface ProtectResult {
  port: number;
  protocol: string;
  already_protected: boolean;
  winnat_was_running: boolean;
  winnat_stopped: boolean;
  winnat_started: boolean;
  detail: string;
}

export default function PortScanner() {
  const { t } = useTranslation();
  const [portInput, setPortInput] = useState("");
  const [status, setStatus] = useState<PortStatus | null>(null);
  const [checking, setChecking] = useState(false);
  const [releasing, setReleasing] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const [reservedRanges, setReservedRanges] = useState<ReservedRange[] | null>(null);
  const [loadingReserved, setLoadingReserved] = useState(false);
  // 保留端口管理：起始端口 + 数量（添加/删除都按「起始 + 数量」这一组参数，与 netsh 一致）
  const [rangeStart, setRangeStart] = useState("");
  const [rangeCount, setRangeCount] = useState("");
  const [rangeBusy, setRangeBusy] = useState(false);
  // 禁止端口被预留：单个端口 → 停 WinNAT → netsh 排除 → 启 WinNAT
  const [protectPort, setProtectPort] = useState("");
  const [protecting, setProtecting] = useState(false);
  const [protectDetail, setProtectDetail] = useState<string | null>(null);
  const [protectMsg, setProtectMsg] = useState<{ ok: boolean; text: string } | null>(null);
  // 二次确认统一走 app 规范里的 ConfirmDialogHost（原生 window.confirm 样式跟系统、还会阻塞事件循环）
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);

  const mutationInFlight = useRef(false);
  const queryInFlight = useRef(false);
  /** 确认通过后真正执行；成功后顺手刷新保留段列表与当前查询结果 */
  const runProtect = async (port: number) => {
    if (mutationInFlight.current) return;
    mutationInFlight.current = true;
    setProtecting(true);
    setProtectMsg(null);
    setProtectDetail(null);
    try {
      const res = await invoke<ProtectResult>("protect_port_from_reservation", {
        port,
        protocol: "tcp",
      });
      const key = res.already_protected
        ? "portscan.protectAlready"
        : res.winnat_was_running
          ? res.winnat_started
            ? "portscan.protectDone"
            : "portscan.protectDoneNoNat"
          : "portscan.protectDoneNatIdle";
      // WinNAT 原本没跑、或本来就已经保护过，都不算「没恢复」的告警
      const ok = res.already_protected || !res.winnat_was_running || res.winnat_started;
      setProtectMsg({ ok, text: t(key, { port }) });
      setProtectDetail(res.detail || null);
      setReservedRanges(await invoke<ReservedRange[]>("get_reserved_ports"));
      if (status?.port === port) {
        setStatus(await invoke<PortStatus>("check_port_status", { portStr: String(port) }));
      }
    } catch (e: any) {
      setProtectMsg({ ok: false, text: String(e) });
    } finally {
      mutationInFlight.current = false;
      setProtecting(false);
    }
  };

  const askProtect = (port: number) => {
    setConfirmRequest({
      title: t("portscan.protect"),
      desc: t("portscan.protectConfirm", { port }),
      confirmText: t("portscan.protect"),
      onConfirm: () => void runProtect(port),
    });
  };

  const handleProtect = () => {
    const port = Number(protectPort.trim());
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      setProtectMsg({ ok: false, text: t("portscan.rangeInvalid") });
      return;
    }
    askProtect(port);
  };

  const runRange = async (action: "add" | "delete") => {
    const start = Number(rangeStart.trim());
    const count = Number(rangeCount.trim() || "1");
    if (!Number.isInteger(start) || !Number.isInteger(count)) {
      setErrorMsg(t("portscan.rangeInvalid"));
      return;
    }
    if (mutationInFlight.current) return;
    mutationInFlight.current = true;
    setRangeBusy(true);
    setErrorMsg(null);
    setSuccessMsg(null);
    try {
      await invoke(action === "add" ? "add_reserved_ports" : "delete_reserved_ports", {
        start,
        count,
        protocol: "tcp",
      });
      setSuccessMsg(
        action === "add"
          ? t("portscan.addedRange", { start, end: start + count - 1 })
          : t("portscan.deletedRange", { start, end: start + count - 1 }),
      );
      // 列表变了，重新拉一次
      setReservedRanges(await invoke<ReservedRange[]>("get_reserved_ports"));
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      mutationInFlight.current = false;
      setRangeBusy(false);
    }
  };

  const deleteRow = async (r: ReservedRange) => {
    if (r.managed) return;
    if (mutationInFlight.current) return;
    mutationInFlight.current = true;
    setRangeBusy(true);
    setErrorMsg(null);
    setSuccessMsg(null);
    try {
      await invoke("delete_reserved_ports", {
        start: r.start,
        count: r.end - r.start + 1,
        protocol: "tcp",
      });
      setSuccessMsg(t("portscan.deletedRange", { start: r.start, end: r.end }));
      setReservedRanges(await invoke<ReservedRange[]>("get_reserved_ports"));
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      mutationInFlight.current = false;
      setRangeBusy(false);
    }
  };

  const handleCheck = async () => {
    if (!portInput.trim() || queryInFlight.current) return;
    queryInFlight.current = true;
    setChecking(true);
    setErrorMsg(null);
    setSuccessMsg(null);
    try {
      const res = await invoke<PortStatus>("check_port_status", { portStr: portInput.trim() });
      setStatus(res);
    } catch (e: any) {
      setErrorMsg(String(e));
      setStatus(null);
    } finally {
      queryInFlight.current = false;
      setChecking(false);
    }
  };

  const runRelease = async () => {
    if (!status || !status.occupied) return;
    if (mutationInFlight.current) return;
    mutationInFlight.current = true;
    setReleasing(true);
    setErrorMsg(null);
    setSuccessMsg(null);
    try {
      const msg = await invoke<string>("kill_port_owner", { portStr: status.port.toString() });
      setSuccessMsg(msg);
      const res = await invoke<PortStatus>("check_port_status", { portStr: status.port.toString() });
      setStatus(res);
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      mutationInFlight.current = false;
      setReleasing(false);
    }
  };

  const handleRelease = () => {
    if (!status || !status.occupied || !status.owner) return;
    setConfirmRequest({
      title: t("portscan.killProc"),
      desc: t("portscan.releaseConfirm", {
        proc: status.owner.process_name,
        pid: status.owner.pid,
        port: status.port,
      }),
      confirmText: t("portscan.killProc"),
      danger: true,
      onConfirm: () => void runRelease(),
    });
  };

  const handleShowReserved = async () => {
    if (reservedRanges) { setReservedRanges(null); return; }
    setLoadingReserved(true);
    setErrorMsg(null);
    try {
      const ranges = await invoke<ReservedRange[]>("get_reserved_ports");
      setReservedRanges(ranges);
    } catch (e: any) {
      setErrorMsg(String(e));
    } finally {
      setLoadingReserved(false);
    }
  };

  return (
    <div className="grid h-full min-h-0 grid-cols-1 lg:grid-cols-2 gap-4 overflow-y-auto">
      {/* 端口查询 */}
      <div className="glass-panel flex min-h-0 flex-col rounded-panel border border-white/5 p-5">
        <div className="flex shrink-0 items-center gap-2 border-b border-white/5 pb-2">
          <Search className="w-4 h-4 text-blue-400" />
          <h4 className="font-semibold text-white text-body">{t("portscan.title")}</h4>
        </div>

        <div className="mt-3 flex shrink-0 gap-2">
          <input
            type="number"
            value={portInput}
            onChange={(e) => setPortInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && handleCheck()}
            aria-label={t("portscan.portPh")}
            className="ui-input h-9 flex-1 min-w-0 px-3"
            placeholder={t("portscan.portPh")}
          />
          <button onClick={handleCheck} disabled={checking || !portInput}
            className="ui-btn ui-btn-primary h-8 px-3">
            {checking ? t("portscan.checking") : t("portscan.check")}
          </button>
        </div>

        <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
          {errorMsg && (
            <div className="p-3 bg-red-500/10 border border-red-500/20 text-red-400 rounded-card text-body flex items-center gap-1.5">
              <AlertTriangle className="w-3.5 h-3.5" /> {errorMsg}
            </div>
          )}
          {successMsg && (
            <div className="p-3 bg-emerald-500/10 border border-emerald-500/20 text-emerald-400 rounded-card text-body flex items-center gap-1.5">
              <CheckCircle className="w-3.5 h-3.5" /> {successMsg}
            </div>
          )}

          {status && (
            <div className="space-y-3">
              <div className="flex items-center justify-between bg-black/20 p-3 rounded-card border border-white/5">
                <div>
                  <span className="text-tiny text-slate-500 font-mono">{t("portscan.portLabel", { n: status.port })}</span>
                  <p className="text-body text-white font-semibold mt-0.5">
                    {status.occupied && t("portscan.occupiedBy", { name: status.owner?.process_name })}
                    {!status.occupied && status.reserved && t("portscan.reserved")}
                    {!status.occupied && !status.reserved && status.protected && t("portscan.protectedStatus")}
                    {!status.occupied && !status.reserved && !status.protected && t("portscan.free")}
                  </p>
                </div>
                {status.occupied ? (
                  <span className="px-2 py-0.5 rounded bg-red-500/10 border border-red-500/20 text-micro text-red-400 font-semibold">{t("portscan.occupiedBadge")}</span>
                ) : status.reserved ? (
                  <span className="px-2 py-0.5 rounded bg-amber-500/10 border border-amber-500/20 text-micro text-amber-400 font-semibold">{t("portscan.reservedBadge")}</span>
                ) : status.protected ? (
                  <span className="px-2 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/20 text-micro text-emerald-400 font-semibold">{t("portscan.protectedBadge")}</span>
                ) : (
                  <span className="px-2 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/20 text-micro text-emerald-400 font-semibold">{t("portscan.freeBadge")}</span>
                )}
              </div>

              {status.reserved && (
                <div className="text-tiny text-amber-400/90 bg-amber-500/5 border border-amber-500/10 p-2.5 rounded-ctl flex items-start gap-1.5">
                  <ShieldAlert className="w-3 h-3 mt-0.5 flex-shrink-0" />
                  <span className="flex-1">{t("portscan.reservedHint")}</span>
                  <button
                    onClick={() => askProtect(status.port)}
                    disabled={protecting}
                    className="shrink-0 px-2 py-0.5 rounded text-micro font-semibold bg-amber-500/20 hover:bg-amber-500/30 text-amber-200 cursor-pointer disabled:opacity-50"
                  >
                    {t("portscan.protect")}
                  </button>
                </div>
              )}

              {!status.occupied && !status.reserved && status.protected && (
                <p className="text-tiny text-emerald-400/90 bg-emerald-500/5 border border-emerald-500/10 p-2.5 rounded-ctl flex items-start gap-1.5">
                  <ShieldCheck className="w-3 h-3 mt-0.5 flex-shrink-0" />
                  {t("portscan.protectedHint")}
                </p>
              )}

              {status.occupied && status.owner && (
                <div className="bg-black/10 border border-white/5 rounded-card p-3 space-y-3">
                  <div className="grid grid-cols-2 gap-3 font-mono text-tiny">
                    <div>
                      <span className="text-slate-500 block">{t("portscan.pid")}</span>
                      <span className="text-slate-300 font-semibold">{status.owner.pid}</span>
                    </div>
                    <div>
                      <span className="text-slate-500 block">{t("portscan.procName")}</span>
                      <span className="text-slate-300 font-semibold flex items-center gap-1">
                        <Cpu className="w-3 h-3 text-blue-400" /> {status.owner.process_name}
                      </span>
                    </div>
                  </div>
                  <button onClick={handleRelease} disabled={releasing}
                    className="w-full py-2 bg-red-600 hover:bg-red-500 disabled:opacity-50 text-white rounded-ctl text-body font-semibold cursor-pointer transition-all flex items-center justify-center gap-1.5">
                    <Trash2 className="w-3 h-3" />
                    {releasing ? t("portscan.killing") : t("portscan.killProc")}
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* 系统保留端口 */}
      <div className="glass-panel flex min-h-0 flex-col rounded-panel border border-white/5 p-5">
        <div className="flex shrink-0 items-center justify-between">
          <div className="flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-amber-400" />
            <h4 className="font-semibold text-white text-body">{t("portscan.reservedTitle")}</h4>
          </div>
          <button onClick={handleShowReserved} disabled={loadingReserved}
            className="flex items-center gap-1.5 px-3 py-1.5 bg-white/5 hover:bg-white/10 text-slate-300 rounded-ctl text-tiny border border-white/5 cursor-pointer">
            <List className={`w-3 h-3 ${loadingReserved ? "animate-spin" : ""}`} />
            {reservedRanges ? t("portscan.collapse") : loadingReserved ? t("portscan.loading") : t("portscan.viewReserved")}
          </button>
        </div>

        {/* 禁止被预留：单个端口 → net stop winnat → netsh 排除 → net start winnat */}
        <div className="mt-3 shrink-0 rounded-card border border-amber-500/15 bg-amber-500/5 p-2.5">
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="number"
              value={protectPort}
              onChange={(e) => setProtectPort(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && void handleProtect()}
              placeholder={t("portscan.protectPh")}
              className="w-28 glass-input px-2 py-1 text-tiny"
            />
            <button
              onClick={() => void handleProtect()}
              disabled={protecting || !protectPort.trim()}
              className="px-2.5 py-1 rounded-md text-tiny font-semibold bg-amber-500/20 hover:bg-amber-500/30 text-amber-200 cursor-pointer disabled:opacity-50"
            >
              {protecting ? t("portscan.protecting") : t("portscan.protect")}
            </button>
            <span className="flex-1 min-w-[8rem] text-micro text-slate-500">{t("portscan.protectHint")}</span>
          </div>
          {protectMsg && (
            <p className={`mt-1.5 text-micro ${protectMsg.ok ? "text-emerald-400" : "text-red-400"}`}>
              {protectMsg.text}
            </p>
          )}
          {protectDetail && (
            <pre className="mt-1.5 max-h-24 overflow-y-auto text-micro font-mono text-slate-500 whitespace-pre-wrap">{protectDetail}</pre>
          )}
        </div>

        {/* 管理：添加 / 删除一段保留端口（netsh excludedportrange，需要管理员权限） */}
        {reservedRanges && (
          <div className="mt-3 shrink-0 flex flex-wrap items-center gap-2">
            <input
              value={rangeStart}
              onChange={(e) => setRangeStart(e.target.value)}
              placeholder={t("portscan.rangeStartPh")}
              className="w-24 glass-input px-2 py-1 text-tiny"
            />
            <input
              value={rangeCount}
              onChange={(e) => setRangeCount(e.target.value)}
              placeholder={t("portscan.rangeCountPh")}
              className="w-20 glass-input px-2 py-1 text-tiny"
            />
            <button
              onClick={() => void runRange("add")}
              disabled={rangeBusy || !rangeStart.trim()}
              className="px-2.5 py-1 rounded-md text-tiny font-semibold bg-amber-500/20 hover:bg-amber-500/30 text-amber-200 cursor-pointer disabled:opacity-50"
            >
              {t("portscan.addRange")}
            </button>
            <button
              onClick={() => void runRange("delete")}
              disabled={rangeBusy || !rangeStart.trim()}
              className="px-2.5 py-1 rounded-md text-tiny font-semibold bg-rose-600/20 hover:bg-rose-600/30 text-rose-300 cursor-pointer disabled:opacity-50"
            >
              {t("portscan.deleteRange")}
            </button>
          </div>
        )}
        {reservedRanges && <p className="mt-1.5 shrink-0 text-micro text-slate-500">{t("portscan.rangeAdminHint")}</p>}

        <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
          {reservedRanges && (
            reservedRanges.length === 0 ? (
              <p className="text-tiny text-slate-500 py-2">{t("portscan.noReserved")}</p>
            ) : (
              <table className="w-full text-tiny">
                <thead className="sticky top-0 bg-surface-deep">
                  <tr className="text-slate-400 font-semibold border-b border-white/5">
                    <td className="py-1.5 pr-3">{t("portscan.startPort")}</td>
                    <td className="py-1.5 pr-3">{t("portscan.endPort")}</td>
                    <td className="py-1.5 pr-3">{t("portscan.portCount")}</td>
                    <td className="py-1.5 pr-3">{t("portscan.relatedProc")}</td>
                    <td className="py-1.5 pr-3">{t("portscan.source")}</td>
                    <td className="py-1.5">{t("portscan.op")}</td>
                  </tr>
                </thead>
                <tbody className="text-slate-300 divide-y divide-white/[0.03]">
                  {reservedRanges.map((r, i) => (
                    <tr data-ctx-row key={i} className="hover:bg-white/[0.02]">
                      <td className="py-1 font-mono">{r.start}</td>
                      <td className="py-1 font-mono">{r.end}</td>
                      <td className="py-1 font-mono text-slate-500">{r.end - r.start + 1}</td>
                      <td className="py-1 text-slate-400">{r.process || "-"}</td>
                      <td className="py-1">
                        <span className={r.managed ? "text-slate-500" : "text-amber-300"}>
                          {r.managed ? t("portscan.srcDynamic") : t("portscan.srcManual")}
                        </span>
                      </td>
                      <td className="py-1">
                        <button
                          onClick={() => void deleteRow(r)}
                          disabled={rangeBusy || r.managed}
                          title={r.managed ? t("portscan.managedHint") : t("portscan.deleteRow")}
                          className="px-1.5 py-0.5 rounded text-micro bg-rose-600/15 hover:bg-rose-600/25 text-rose-300 cursor-pointer disabled:opacity-30 disabled:cursor-not-allowed"
                        >
                          {t("portscan.deleteRow")}
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          )}
        </div>
      </div>

      {/* 统一确认弹窗：禁止被预留 / 结束进程释放端口 */}
      <ConfirmDialogHost request={confirmRequest} onClose={() => setConfirmRequest(null)} />
    </div>
  );
}
