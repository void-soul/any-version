import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw, Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ScannedProgram } from "./types";
import { desktopSourceLabelKey, filterDesktopApps } from "./DesktopAppsTab.model";

interface DesktopAppsTabProps {
  selectedTarget: string;
  onSelect: (prog: ScannedProgram) => void;
}

export default function DesktopAppsTab({ selectedTarget, onSelect }: DesktopAppsTabProps) {
  const { t } = useTranslation();
  const [list, setList] = useState<ScannedProgram[]>([]);
  const [scanning, setScanning] = useState(false);
  const [search, setSearch] = useState("");

  useEffect(() => {
    let cancelled = false;
    setScanning(true);
    invoke<ScannedProgram[]>("launcher_scan_desktop")
      .then((data) => {
        if (!cancelled) setList(data);
      })
      .catch((e) => console.error(e))
      .finally(() => {
        if (!cancelled) setScanning(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleRescan = async () => {
    setScanning(true);
    try {
      const data = await invoke<ScannedProgram[]>("launcher_scan_desktop");
      setList(data);
    } catch (e) {
      console.error(e);
    } finally {
      setScanning(false);
    }
  };

  const filtered = filterDesktopApps(list, search);

  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between">
        <label className="text-body font-medium text-slate-400">{t("additem.desktopLabel")}</label>
        <button
          type="button"
          onClick={handleRescan}
          disabled={scanning}
          className="text-body text-[var(--module-accent)] hover:text-white flex items-center gap-1 cursor-pointer"
        >
          <RefreshCw className={`w-3 h-3 ${scanning ? "animate-spin" : ""}`} />
          {t("additem.rescanMenu")}
        </button>
      </div>

      <div className="relative">
        <Search className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 text-slate-500" />
        <input
          type="text"
          autoComplete="off"
          spellCheck={false}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t("additem.searchDesktop")}
          className="w-full bg-white/5 border border-white/10 rounded-card pl-9 pr-3 py-1.5 text-body text-white focus:outline-none focus:border-[var(--module-accent)] select-text"
        />
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 max-h-48 overflow-y-auto p-1 bg-white/[0.02] border border-white/5 rounded-card">
        {filtered.map((prog, idx) => {
          const key = desktopSourceLabelKey(prog.category);
          const sourceText = key ? t(key) : prog.category || prog.target;
          return (
            <button
              type="button"
              key={`${prog.target}-${idx}`}
              onClick={() => onSelect(prog)}
              title={prog.target}
              className={`p-2 rounded-card text-left border transition cursor-pointer flex items-center gap-2.5 ${
                selectedTarget === prog.target
                  ? "ui-selected border-[var(--module-accent-ring)]"
                  : "bg-white/[0.02] border-white/5 text-slate-300 hover:bg-white/[0.05]"
              }`}
            >
              {prog.icon ? (
                <img src={prog.icon} className="w-6 h-6 object-contain flex-shrink-0" alt="" />
              ) : (
                <span className="text-base">🚀</span>
              )}
              <div className="min-w-0">
                <p className="text-body font-medium truncate">{prog.name}</p>
                <p className="text-tiny text-slate-500 truncate">{sourceText}</p>
              </div>
            </button>
          );
        })}
        {!scanning && filtered.length === 0 && (
          <p className="col-span-full text-body text-slate-500 text-center py-4">
            {t("additem.desktopEmpty")}
          </p>
        )}
        {scanning && list.length === 0 && (
          <p className="col-span-full text-body text-slate-500 text-center py-4">
            {t("additem.desktopScanning")}
          </p>
        )}
      </div>
    </div>
  );
}
