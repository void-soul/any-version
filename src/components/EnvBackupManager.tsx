import { useState, useEffect, useRef } from "react";

import { useTranslation } from "react-i18next";
import { btnPrimary, btnSecondary } from "./shared/Button";
import { ConfirmDialogHost, type ConfirmRequest } from "./shared/ConfirmDialog";
import { alertError } from "./shared/ThemedAlert";
import { invoke } from "@tauri-apps/api/core";
import {
  ShieldCheck,
  Trash2,
  RefreshCw,
  Clock,
  FileText,
  Plus,
  RotateCcw,
  AlertTriangle,
  Search,
  CheckCircle,
  Info,
  Wrench
} from "lucide-react";

interface EnvBackup {
  id: string;
  timestamp: string;
  description: string;
  user_vars: Record<string, string>;
  sys_vars: Record<string, string>;
}

export default function EnvBackupManager() {
  const { t } = useTranslation();
  const [backups, setBackups] = useState<EnvBackup[]>([]);
  const [loading, setLoading] = useState(false);
  const [creating, setCreating] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [repairLog] = useState<string[] | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  // Description for new backup
  const [description, setDescription] = useState("");
  const [showCreateForm, setShowCreateForm] = useState(false);

  // Selected backup for details view
  const [selectedBackup, setSelectedBackup] = useState<EnvBackup | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [restoreMessage, setRestoreMessage] = useState<{ text: string; isError: boolean } | null>(null);

  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const [listError, setListError] = useState("");
  const alive = useRef(false);
  const generation = useRef(0);
  const mutation = useRef(false);
  const fetchBackups = async () => {
    if (!alive.current) return;
    const request = ++generation.current;
    setLoading(true);
    try {
      const list = await invoke<EnvBackup[]>("list_env_backups");
      if (!alive.current || request !== generation.current) return;
      setBackups(list); setListError("");

      setSelectedBackup((previous) => list.find((backup) => backup.id === previous?.id) ?? list[0] ?? null);
    } catch (e) {
      if (alive.current && request === generation.current) setListError(String(e));
    } finally {
      if (alive.current && request === generation.current) setLoading(false);
    }
  };

  useEffect(() => {
    alive.current = true;
    void fetchBackups();
    return () => { alive.current = false; generation.current++; };
  }, []);

  const handleCreateBackup = async () => {
    if (mutation.current) return;
    mutation.current = true;
    setCreating(true);
    setRestoreMessage(null);
    try {
      const desc = description.trim() || t("envbackup.defaultDesc");
      const newBackup = await invoke<EnvBackup>("create_env_backup", { description: desc });
      setDescription("");
      setShowCreateForm(false);
      await fetchBackups();
      setSelectedBackup(newBackup);
    } catch (e: any) {
      alertError(t("envbackup.createFail", { err: String(e) }));
    } finally {
      mutation.current = false;
      if (alive.current) setCreating(false);
    }
  };

  const deleteBackup = async (id: string) => {
    if (mutation.current) return;
    mutation.current = true;
    setDeletingId(id);
    try {
      await invoke("delete_env_backup", { id });
      if (selectedBackup?.id === id) {
        setSelectedBackup(null);
      }
      await fetchBackups();
    } catch (e: any) {
      alertError(t("envbackup.delFail", { err: String(e) }));
    } finally {
      mutation.current = false;
      if (alive.current) setDeletingId(null);
    }
  };

  const restoreBackup = async (id: string) => {
    if (mutation.current) return;
    mutation.current = true;
    setRestoring(true);
    setRestoreMessage(null);
    try {
      await invoke("restore_env_backup", { id });
      setRestoreMessage({ text: t("envbackup.restoreOk"), isError: false });
    } catch (e: any) {
      // If error is related to admin permission warnings, display it as a warning instead of generic alert
      // （backendErrors 包装后原始中文消息保存在 rawMessage，这里用它做精确判断）
      const raw = (e as Error & { rawMessage?: string }).rawMessage ?? String(e);
      if (raw.includes("系统级环境变量恢复失败")) {
        setRestoreMessage({ text: String(e), isError: true });
      } else {
        alertError(t("envbackup.restoreFail", { err: String(e) }));
      }
    } finally {
      mutation.current = false;
      if (alive.current) setRestoring(false);
    }
  };

  // Filter variables based on search query
  const getFilteredVars = (vars: Record<string, string>) => {
    if (!searchQuery) return Object.entries(vars);
    const query = searchQuery.toLowerCase();
    return Object.entries(vars).filter(
      ([key, val]) => key.toLowerCase().includes(query) || val.toLowerCase().includes(query)
    );
  };

  return (
    <div className="ui-card p-4 space-y-5">
      <ConfirmDialogHost request={confirmRequest} onClose={() => setConfirmRequest(null)} />
      {listError && <p role="alert" className="ui-note-error">{listError}</p>}
      {/* Section header */}
      <div className="flex flex-wrap gap-3 items-center justify-between pb-3 border-b border-white/5">
        <div className="flex items-center gap-2">
          <ShieldCheck className="w-4 h-4 text-[var(--module-accent)]" />
          <div>
            <h3 className="text-body font-semibold text-white">{t("envbackup.title")}</h3>
            <p className="text-micro text-slate-500 mt-0.5">
              {t("envbackup.subtitle")}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => setShowCreateForm(!showCreateForm)}
            className={btnPrimary}
          >
            <Plus className="w-4 h-4" />
            {t("envbackup.create")}
          </button>

          <button
            onClick={fetchBackups}
            disabled={loading}
            className={btnSecondary}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            {t("envbackup.refresh")}
          </button>

          {/* <button
            onClick={handleRepairRegistry}
            disabled={repairing}
            className="flex items-center gap-1.5 px-4 py-2 bg-amber-600 hover:bg-amber-500 text-white rounded-card text-body font-semibold shadow-lg shadow-amber-500/20 cursor-pointer transition-all hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50"
          >
            <Wrench className="w-4 h-4" />
            {repairing ? "修复中..." : "修复注册表"}
          </button> */}
        </div>
      </div>

      {/* Backup Form Overlay/Dropdown */}
      {showCreateForm && (
        <div className="glass-panel p-5 rounded-panel border border-white/5 space-y-4 max-w-xl animate-fadeIn">
          <h3 className="text-body font-semibold text-white">{t("envbackup.createFormTitle")}</h3>
          <div className="space-y-3">
            <input
              type="text"
              placeholder={t("envbackup.descPh")}
              disabled={creating}
              aria-label={t("envbackup.descPh")}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="ui-input h-9 w-full px-2.5"
            />
            <div className="flex justify-end gap-2 text-body">
              <button
                onClick={() => setShowCreateForm(false)}
                className={btnSecondary}
              >
                {t("envbackup.cancel")}
              </button>
              <button
                onClick={handleCreateBackup}
                disabled={creating || restoring || deletingId !== null}
                className={btnPrimary}
              >
                {creating ? t("envbackup.backingUp") : t("envbackup.backupNow")}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Restore Result Notification Alert */}
      {restoreMessage && (
        <div role={restoreMessage.isError ? "alert" : "status"} className={`p-4 rounded-card border flex items-start gap-3 animate-fadeIn ${restoreMessage.isError
            ? "bg-amber-500/10 border-amber-500/20 text-amber-300"
            : "bg-emerald-500/10 border-emerald-500/20 text-emerald-400"
          }`}>
          {restoreMessage.isError ? (
            <AlertTriangle className="w-5 h-5 flex-shrink-0 text-amber-400 mt-0.5" />
          ) : (
            <CheckCircle className="w-5 h-5 flex-shrink-0 text-emerald-400 mt-0.5" />
          )}
          <div>
            <h4 className="font-semibold text-body">{restoreMessage.isError ? t("envbackup.restoreWarnTitle") : t("envbackup.restoreOkTitle")}</h4>
            <p className="text-caption mt-1 leading-relaxed whitespace-pre-line">{restoreMessage.text}</p>
          </div>
        </div>
      )}

      {/* Repair Log */}
      {repairLog && repairLog.length > 0 && (
        <div className="glass-panel p-4 rounded-panel border border-amber-500/20 animate-fadeIn max-h-64 overflow-y-auto">
          <h4 className="text-body font-semibold text-amber-300 mb-2 flex items-center gap-1.5">
            <Wrench className="w-3.5 h-3.5" />
            {t("envbackup.repairLog")}
          </h4>
          <div className="space-y-0.5">
            {repairLog.map((line, i) => {
              const isError = line.startsWith("❌");
              const isWarning = line.startsWith("⚠️");
              const isOk = line.startsWith("OK");
              const isInfo = line.startsWith("ℹ️");
              return (
                <p key={i} className={`text-tiny leading-relaxed font-mono ${isError ? "text-red-400" :
                    isWarning ? "text-amber-300" :
                      isOk ? "text-slate-500" :
                        isInfo ? "text-blue-300" :
                          "text-emerald-400"
                  }`}>
                  {line}
                </p>
              );
            })}
          </div>
        </div>
      )}



      <div className="grid grid-cols-1 lg:grid-cols-12 gap-6">
        {/* Left pane: Backups History */}
        <div className="lg:col-span-5 glass-panel rounded-panel border border-white/5 overflow-hidden flex flex-col h-[520px]">
          <div className="p-4 bg-white/3 border-b border-white/5 flex items-center justify-between">
            <span className="text-body font-semibold text-slate-300">{t("envbackup.historyTitle")}</span>
            <span className="text-tiny text-slate-500">{t("envbackup.count", { count: backups.length })}</span>
          </div>

          <div className="flex-1 overflow-y-auto divide-y divide-white/5">
            {loading ? (
              <div className="p-12 text-center text-slate-500">
                <RefreshCw className="w-6 h-6 animate-spin text-blue-400 mx-auto mb-3" />
                {t("envbackup.loading")}
              </div>
            ) : backups.length === 0 ? (
              <div className="p-12 text-center text-slate-500 space-y-2">
                <ShieldCheck className="w-10 h-10 text-slate-600 mx-auto" />
                <p className="text-body font-medium text-slate-400">{t("envbackup.empty")}</p>
                <p className="text-tiny text-slate-500 max-w-[240px] mx-auto leading-relaxed">{t("envbackup.emptyHint")}</p>
              </div>
            ) : (
              backups.map((b) => {
                const isSelected = selectedBackup?.id === b.id;
                const totalVars = Object.keys(b.user_vars).length + Object.keys(b.sys_vars).length;
                return (
                  <div data-ctx-row="click"
                    key={b.id}
                    onClick={() => {
                      setSelectedBackup(b);
                      setRestoreMessage(null);
                    }}
                    className={`p-4 flex flex-col gap-2 hover:bg-white/2 cursor-pointer transition-all ${isSelected ? "bg-[var(--module-accent-soft)] border-l-2 border-[var(--module-accent-ring)]" : ""
                      }`}
                  >
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-1.5 text-tiny text-slate-400 font-mono">
                        <Clock className="w-3.5 h-3.5 text-slate-500" />
                        {b.timestamp}
                      </div>

                      <button
                        onClick={(e) => { e.stopPropagation(); if (!mutation.current) setConfirmRequest({ desc: t("envbackup.delConfirm"), danger: true, onConfirm: () => { void deleteBackup(b.id); } }); }}
                        disabled={creating || restoring || deletingId !== null}
                        className="p-1 hover:bg-red-500/10 hover:text-red-400 rounded text-slate-500 transition-all cursor-pointer"
                        title={t("envbackup.delTitle")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>

                    <h4 className="font-semibold text-white text-body leading-snug">{b.description}</h4>

                    <div className="flex items-center gap-3 text-tiny text-slate-500">
                      <span>{t("envbackup.userVars")}<strong className="text-slate-300 font-mono">{Object.keys(b.user_vars).length}</strong></span>
                      <span>{t("envbackup.sysVars")}<strong className="text-slate-300 font-mono">{Object.keys(b.sys_vars).length}</strong></span>
                      <span className="text-slate-600">•</span>
                      <span>{t("envbackup.totalItems", { count: totalVars })}</span>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>

        {/* Right pane: Backup Variables Inspection & Restore */}
        <div className="lg:col-span-7 flex flex-col h-[520px]">
          {selectedBackup ? (
            <div className="flex-1 glass-panel rounded-panel border border-white/5 overflow-hidden flex flex-col">
              {/* Backup details header */}
              <div className="p-5 border-b border-white/5 flex items-center justify-between bg-white/2">
                <div className="min-w-0">
                  <h3 className="text-body font-semibold text-white truncate">{selectedBackup.description}</h3>
                  <p className="text-tiny text-slate-400 mt-1">{t("envbackup.createdAt", { time: selectedBackup.timestamp, id: selectedBackup.id })}</p>
                </div>

                <button
                  onClick={() => { const id = selectedBackup.id; if (!mutation.current) setConfirmRequest({ desc: t("envbackup.restoreConfirm"), danger: true, onConfirm: () => { void restoreBackup(id); } }); }}
                  disabled={creating || restoring || deletingId !== null}
                  className="px-4 py-2 bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white rounded-card text-body font-semibold flex items-center gap-1.5 shadow-lg shadow-emerald-500/10 cursor-pointer transition-all hover:scale-[1.02] active:scale-[0.98]"
                >
                  <RotateCcw className={`w-3.5 h-3.5 ${restoring ? "animate-spin" : ""}`} />
                  {restoring ? t("envbackup.restoring") : t("envbackup.restore")}
                </button>
              </div>

              {/* Operations & search bar */}
              <div className="p-4 bg-white/1 border-b border-white/5 flex items-center gap-3">
                <div className="relative flex-1">
                  <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-2.5" />
                  <input
                    type="text"
                    placeholder={t("envbackup.searchPh")}
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    className="w-full glass-input pl-9 pr-3.5 py-1.5 text-caption font-sans"
                  />
                </div>
              </div>

              {/* Variables List Tables */}
              <div className="flex-1 overflow-y-auto p-5 space-y-6">
                {/* User Variables */}
                <div className="space-y-2">
                  <div className="flex items-center gap-1.5">
                    <FileText className="w-4 h-4 text-blue-400" />
                    <h4 className="text-body font-semibold text-slate-300">{t("envbackup.userVarsTitle")}</h4>
                  </div>

                  <div className="border border-white/5 rounded-card overflow-hidden font-mono text-tiny">
                    <table className="w-full text-left border-collapse">
                      <thead>
                        <tr className="bg-white/3 text-slate-400 font-semibold border-b border-white/5">
                          <th className="p-2 w-1/3">{t("envbackup.colKey")}</th>
                          <th className="p-2">{t("envbackup.colValue")}</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-white/5 text-slate-300">
                        {getFilteredVars(selectedBackup.user_vars).length === 0 ? (
                          <tr>
                            <td colSpan={2} className="p-4 text-center text-slate-500 italic">{t("envbackup.noMatch")}</td>
                          </tr>
                        ) : (
                          getFilteredVars(selectedBackup.user_vars).map(([k, v]) => (
                            <tr key={k} className="hover:bg-white/1">
                              <td className="p-2 font-semibold text-slate-200 break-all select-text">{k}</td>
                              <td className="p-2 break-all select-text whitespace-pre-wrap">{v}</td>
                            </tr>
                          ))
                        )}
                      </tbody>
                    </table>
                  </div>
                </div>

                {/* System Variables */}
                <div className="space-y-2">
                  <div className="flex items-center gap-1.5">
                    <ShieldCheck className="w-4 h-4 text-[var(--module-accent)]" />
                    <h4 className="text-body font-semibold text-slate-300">{t("envbackup.sysVarsTitle")}</h4>
                  </div>

                  <div className="border border-white/5 rounded-card overflow-hidden font-mono text-tiny">
                    <table className="w-full text-left border-collapse">
                      <thead>
                        <tr className="bg-white/3 text-slate-400 font-semibold border-b border-white/5">
                          <th className="p-2 w-1/3">{t("envbackup.colKey")}</th>
                          <th className="p-2">{t("envbackup.colValue")}</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-white/5 text-slate-300">
                        {getFilteredVars(selectedBackup.sys_vars).length === 0 ? (
                          <tr>
                            <td colSpan={2} className="p-4 text-center text-slate-500 italic">{t("envbackup.noMatch")}</td>
                          </tr>
                        ) : (
                          getFilteredVars(selectedBackup.sys_vars).map(([k, v]) => (
                            <tr key={k} className="hover:bg-white/1">
                              <td className="p-2 font-semibold text-slate-200 break-all select-text">{k}</td>
                              <td className="p-2 break-all select-text whitespace-pre-wrap">{v}</td>
                            </tr>
                          ))
                        )}
                      </tbody>
                    </table>
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <div className="flex-1 glass-panel rounded-panel border border-white/5 flex flex-col items-center justify-center text-center text-slate-500 p-8">
              <Info className="w-12 h-12 text-slate-600 mb-4" />
              <p className="text-body font-medium text-slate-400">{t("envbackup.selectHint")}</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
