import { useState, useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { btnPrimary, btnSecondary } from "./shared/Button";
import { invoke } from "@tauri-apps/api/core";
import { 
  ArrowUp, 
  ArrowDown, 
  Trash2, 
  Plus, 
  RefreshCw, 
  Save, 
  ShieldAlert, 
  Folder, 
  CheckCircle, 
  AlertTriangle, 
  ChevronsUp, 
  ChevronsDown,
  Info
} from "lucide-react";

interface PathDirectoryInfo {
  path: string;
  source: string; // "HKCU" | "HKLM"
  exists: boolean;
  executables: string[];
}

export default function PathEnvManager() {
  const { t } = useTranslation();
  const [paths, setPaths] = useState<PathDirectoryInfo[]>([]);
  const [isAdmin, setIsAdmin] = useState<boolean>(false);
  const [loading, setLoading] = useState<boolean>(false);
  const [saving, setSaving] = useState<boolean>(false);
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [newPathInput, setNewPathInput] = useState<string>("");
  const [newPathSource, setNewPathSource] = useState<"HKCU" | "HKLM">("HKCU");
  const [message, setMessage] = useState<{ text: string; type: "success" | "error" | "info" } | null>(null);

  const [loaded, setLoaded] = useState(false);
  const generation = useRef(0);
  const reading = useRef(false);
  const writing = useRef(false);
  const fetchPaths = async (preserveMessage = false) => {
    if (reading.current) return false;
    const request = ++generation.current;
    reading.current = true;
    setLoading(true);
    if (!preserveMessage) setMessage(null);
    try {
      const adminStatus = await invoke<boolean>("is_admin");
      const data = await invoke<PathDirectoryInfo[]>("get_path_directories");
      if (request !== generation.current) return false;
      setIsAdmin(adminStatus);
      setPaths(data);
      setLoaded(true);
      setSelectedPath((previous) => data.some((item) => item.path === previous) ? previous : data[0]?.path ?? null);
      return true;
    } catch (err: any) {
      if (request !== generation.current) return false;
      setMessage({ text: t("pathenv.loadFail", { err: err.message || String(err) }), type: "error" });
    } finally {
      if (request === generation.current) { reading.current = false; setLoading(false); }
    }
  };

  useEffect(() => {
    void fetchPaths();
    return () => { generation.current++; reading.current = false; };
  }, []);

  // Compute conflict map: exe_name (lowercase) -> list of path directories
  const conflictMap = useMemo(() => {
    const map: Record<string, string[]> = {};
    paths.forEach((p) => {
      if (!p.exists) return;
      p.executables.forEach((exe) => {
        const exeLower = exe.toLowerCase();
        if (!map[exeLower]) {
          map[exeLower] = [];
        }
        map[exeLower].push(p.path);
      });
    });
    return map;
  }, [paths]);

  // Check if a path has any duplicate executables
  const getPathConflicts = (pInfo: PathDirectoryInfo) => {
    if (!pInfo.exists) return [];
    return pInfo.executables.filter((exe) => {
      const exeLower = exe.toLowerCase();
      return conflictMap[exeLower] && conflictMap[exeLower].length > 1;
    });
  };

  const handleMove = (index: number, direction: "up" | "down" | "top" | "bottom") => {
    if (!loaded || reading.current || writing.current) return;
    const list = [...paths];
    const item = list[index];
    const source = item.source;

    // Filter paths by the same source (only move within HKCU or HKLM)
    const sourceIndices = list
      .map((p, idx) => (p.source === source ? idx : -1))
      .filter((idx) => idx !== -1);

    const sourcePosition = sourceIndices.indexOf(index);
    if (sourcePosition === -1) return;

    let targetSourcePosition = sourcePosition;
    if (direction === "up" && sourcePosition > 0) {
      targetSourcePosition = sourcePosition - 1;
    } else if (direction === "down" && sourcePosition < sourceIndices.length - 1) {
      targetSourcePosition = sourcePosition + 1;
    } else if (direction === "top") {
      targetSourcePosition = 0;
    } else if (direction === "bottom") {
      targetSourcePosition = sourceIndices.length - 1;
    }

    if (targetSourcePosition === sourcePosition) return;

    // Rearrange within the combined list
    const targetIndex = sourceIndices[targetSourcePosition];
    list.splice(index, 1);
    list.splice(targetIndex, 0, item);
    setPaths(list);
  };

  const handleDelete = (index: number) => {
    if (!loaded || reading.current || writing.current) return;
    const deletedPath = paths[index].path;
    const list = paths.filter((_, idx) => idx !== index);
    setPaths(list);
    if (selectedPath === deletedPath) {
      setSelectedPath(list.length > 0 ? list[0].path : null);
    }
  };

  const handleAddPath = () => {
    if (!loaded || reading.current || writing.current) return;
    const trimmed = newPathInput.trim();
    if (!trimmed) return;
    
    // Check if duplicate in the same source
    if (paths.some((p) => p.path.toLowerCase() === trimmed.toLowerCase() && p.source === newPathSource)) {
      setMessage({ text: t("pathenv.exists"), type: "error" });
      return;
    }

    // Prepare path item
    const newItem: PathDirectoryInfo = {
      path: trimmed,
      source: newPathSource,
      exists: false, // We'll let backend recheck it on reload or default to false
      executables: []
    };

    // Add to the end of that source
    const list = [...paths];
    const lastIndex = list.map((p, i) => p.source === newPathSource ? i : -1).reduce((acc, curr) => Math.max(acc, curr), -1);
    
    if (lastIndex === -1) {
      list.push(newItem);
    } else {
      list.splice(lastIndex + 1, 0, newItem);
    }

    setPaths(list);
    setSelectedPath(trimmed);
    setNewPathInput("");
    setMessage({ text: t("pathenv.added"), type: "success" });
  };

  const handleSave = async (saveAll: boolean) => {
    if (!loaded || reading.current || writing.current) return;
    writing.current = true;
    setSaving(true);
    setMessage(null);
    try {
      const userPaths = paths.filter((p) => p.source === "HKCU").map((p) => p.path);
      const systemPaths = paths.filter((p) => p.source === "HKLM").map((p) => p.path);

      if (saveAll && !isAdmin) {
        throw new Error(t("pathenv.needAdmin"));
      }

      await invoke("save_path_directories", { 
        userPaths, 
        systemPaths: saveAll ? systemPaths : [], 
        saveSystem: saveAll 
      });
      setMessage({ 
        text: saveAll 
          ? t("pathenv.savedAll") 
          : t("pathenv.savedUser"), 
        type: "success" 
      });
      // Fetch again to refresh exists/executable states
      await fetchPaths(true);
    } catch (err: any) {
      setMessage({ text: t("pathenv.saveFail", { err: err.message || String(err) }), type: "error" });
    } finally {
      writing.current = false;
      setSaving(false);
    }
  };

  // Group paths
  const hkcuPaths = useMemo(() => paths.filter((p) => p.source === "HKCU"), [paths]);
  const hklmPaths = useMemo(() => paths.filter((p) => p.source === "HKLM"), [paths]);

  const selectedPathInfo = useMemo(() => {
    return paths.find((p) => p.path === selectedPath) || null;
  }, [paths, selectedPath]);

  const selectedConflicts = useMemo(() => {
    if (!selectedPathInfo) return [];
    return getPathConflicts(selectedPathInfo);
  }, [selectedPathInfo, conflictMap]);

  return (
    <div className="flex-grow flex flex-col min-h-0 bg-slate-950/20 text-slate-100 rounded-card overflow-hidden border border-white/5">
      {/* 顶部工具栏 */}
      <div className="p-4 border-b border-white/5 bg-slate-900/40 backdrop-blur-md flex flex-wrap items-center justify-between gap-4">
        <div>
          <h2 className="text-title font-bold text-slate-200 font-sans">{t("pathenv.title")}</h2>
          <p className="text-tiny text-slate-400 mt-0.5">
            {t("pathenv.subtitle")}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => void fetchPaths()}
            disabled={loading || saving}
            className={btnSecondary}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            {t("pathenv.refresh")}
          </button>
          
          <button
            onClick={() => handleSave(false)}
            disabled={loading || saving || !loaded}
            className={btnPrimary}
            title={t("pathenv.saveUserTitle")}
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? t("pathenv.saving") : t("pathenv.saveUser")}
          </button>

          <button
            onClick={() => handleSave(true)}
            disabled={loading || saving || !loaded}
            className={btnSecondary}
            title={t("pathenv.saveAllTitle")}
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? t("pathenv.saving") : t("pathenv.saveAll")}
          </button>
        </div>
      </div>

      {/* 管理员权限警告 */}
      {!isAdmin && (
        <div className="px-4 py-2 bg-yellow-500/10 border-b border-yellow-500/20 text-tiny text-yellow-500 flex items-center gap-2">
          <ShieldAlert className="w-4 h-4 flex-shrink-0" />
          <span>{t("pathenv.adminWarn")}</span>
        </div>
      )}

      {/* 提示信息 */}
      {message && (
        <div role={message.type === "error" ? "alert" : "status"} className={`px-4 py-2 border-b text-caption flex items-center gap-2 ${
          message.type === "success" 
            ? "bg-green-500/10 border-green-500/20 text-green-400" 
            : message.type === "error" 
            ? "bg-red-500/10 border-red-500/20 text-red-400" 
            : "bg-blue-500/10 border-blue-500/20 text-blue-400"
        }`}>
          {message.type === "success" ? (
            <CheckCircle className="w-4 h-4 flex-shrink-0" />
          ) : (
            <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          )}
          <span>{message.text}</span>
        </div>
      )}

      {/* 左右分栏面板 */}
      <fieldset disabled={loading || saving || !loaded} className="flex-1 flex min-h-0 min-w-0 overflow-hidden">
        {/* 左栏：路径物理排序 */}
        <div className="flex-1 overflow-y-auto p-4 border-r border-white/5 min-w-[55%]">
          {/* 添加新路径栏 */}
          <div className="mb-4 p-3 bg-white/5 border border-white/5 rounded-card flex flex-wrap items-center gap-2">
            <input
              type="text"
              aria-label={t("pathenv.addPh")}
              placeholder={t("pathenv.addPh")}
              value={newPathInput}
              onChange={(e) => setNewPathInput(e.target.value)}
              className="flex-1 min-w-[200px] ui-input rounded-ctl px-2.5 py-1.5 text-caption text-slate-200 placeholder-slate-500 focus:outline-none focus:border-[var(--module-accent-ring)]"
            />
            <div className="flex items-center gap-1">
              <select
                value={newPathSource}
                onChange={(e) => setNewPathSource(e.target.value as "HKCU" | "HKLM")}
                className="ui-input rounded-ctl px-2 py-1.5 text-caption text-slate-300 focus:outline-none"
              >
                <option value="HKCU">{t("pathenv.optHkcu")}</option>
                <option value="HKLM">{t("pathenv.optHklm")}</option>
              </select>
              <button
                onClick={handleAddPath}
                className="p-1.5 rounded-ctl bg-[var(--module-accent)] hover:bg-[var(--module-accent-strong)] text-white transition-all cursor-pointer"
                title={t("pathenv.addTitle")}
              >
                <Plus className="w-4 h-4" />
              </button>
            </div>
          </div>

          {/* 渲染 HKEY_CURRENT_USER PATH 变量 */}
          <div className="mb-6">
            <div className="flex items-center justify-between mb-2">
              <span className="text-caption font-bold text-slate-400">{t("pathenv.hkcuTitle")}</span>
              <span className="text-tiny text-slate-500 bg-white/5 px-2 py-0.5 rounded-full">{t("pathenv.countItems", { count: hkcuPaths.length })}</span>
            </div>
            <div className="space-y-1.5">
              {paths.map((pInfo, index) => {
                if (pInfo.source !== "HKCU") return null;
                const conflicts = getPathConflicts(pInfo);
                const hasConflicts = conflicts.length > 0;
                const isSelected = selectedPath === pInfo.path;

                return (
                  <div data-ctx-row="click"
                    key={`${pInfo.source}-${pInfo.path}-${index}`}
                    onClick={() => setSelectedPath(pInfo.path)}
                    className={`p-2.5 rounded-card border flex items-center justify-between gap-3 cursor-pointer group transition-all ${
                      isSelected
                        ? "bg-[var(--module-accent-soft)] border-[var(--module-accent-ring)]"
                        : "bg-slate-900/40 border-white/5 hover:border-white/10"
                    }`}
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      {/* 排序操作区 */}
                      <div className="flex items-center gap-0.5 flex-shrink-0 opacity-45 group-hover:opacity-100 transition-all">
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "top"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.top")}
                        >
                          <ChevronsUp className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "up"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.up")}
                        >
                          <ArrowUp className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "down"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.down")}
                        >
                          <ArrowDown className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "bottom"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.bottom")}
                        >
                          <ChevronsDown className="w-3.5 h-3.5" />
                        </button>
                      </div>

                      {/* 目录名称 */}
                      <div className="min-w-0">
                        <div className={`text-caption truncate font-medium ${!pInfo.exists ? "text-red-400 line-through" : "text-slate-200"}`} title={pInfo.path}>
                          {pInfo.path}
                        </div>
                      </div>
                    </div>

                    {/* 状态徽章与删除 */}
                    <div className="flex items-center gap-2 flex-shrink-0">
                      {!pInfo.exists ? (
                        <span className="px-1.5 py-0.5 bg-red-500/10 border border-red-500/20 text-red-500 text-[8px] font-semibold rounded-md">{t("pathenv.badgeMissing")}</span>
                      ) : hasConflicts ? (
                        <span className="px-1.5 py-0.5 bg-yellow-500/10 border border-yellow-500/20 text-yellow-500 text-[8px] font-semibold rounded-md flex items-center gap-0.5">
                          <AlertTriangle className="w-2.5 h-2.5" />
                          {t("pathenv.badgeConflict", { count: conflicts.length })}
                        </span>
                      ) : (
                        <span className="px-1.5 py-0.5 bg-slate-800 border border-slate-700 text-slate-400 text-[8px] font-semibold rounded-md">{t("pathenv.badgeOk")}</span>
                      )}

                      <button
                        onClick={(e) => { e.stopPropagation(); handleDelete(index); }}
                        className="p-1 text-slate-400 hover:text-red-400 hover:bg-red-500/10 rounded transition-all cursor-pointer opacity-0 group-hover:opacity-100"
                        title={t("pathenv.delTitle")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* 渲染 HKEY_LOCAL_MACHINE PATH 变量 */}
          <div>
            <div className="flex items-center justify-between mb-2">
              <span className="text-caption font-bold text-slate-400">{t("pathenv.hklmTitle")}</span>
              <span className="text-tiny text-slate-500 bg-white/5 px-2 py-0.5 rounded-full">{t("pathenv.countItems", { count: hklmPaths.length })}</span>
            </div>
            <div className="space-y-1.5">
              {paths.map((pInfo, index) => {
                if (pInfo.source !== "HKLM") return null;
                const conflicts = getPathConflicts(pInfo);
                const hasConflicts = conflicts.length > 0;
                const isSelected = selectedPath === pInfo.path;

                return (
                  <div data-ctx-row="click"
                    key={`${pInfo.source}-${pInfo.path}-${index}`}
                    onClick={() => setSelectedPath(pInfo.path)}
                    className={`p-2.5 rounded-card border flex items-center justify-between gap-3 cursor-pointer group transition-all ${
                      isSelected
                        ? "bg-[var(--module-accent-soft)] border-[var(--module-accent-ring)]"
                        : "bg-slate-900/40 border-white/5 hover:border-white/10"
                    }`}
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      {/* 排序操作区 */}
                      <div className="flex items-center gap-0.5 flex-shrink-0 opacity-45 group-hover:opacity-100 transition-all">
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "top"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.top")}
                        >
                          <ChevronsUp className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "up"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.up")}
                        >
                          <ArrowUp className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "down"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.down")}
                        >
                          <ArrowDown className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={(e) => { e.stopPropagation(); handleMove(index, "bottom"); }}
                          className="p-0.5 text-slate-400 hover:text-white rounded"
                          title={t("pathenv.bottom")}
                        >
                          <ChevronsDown className="w-3.5 h-3.5" />
                        </button>
                      </div>

                      {/* 目录名称 */}
                      <div className="min-w-0">
                        <div className={`text-caption truncate font-medium ${!pInfo.exists ? "text-red-400 line-through" : "text-slate-200"}`} title={pInfo.path}>
                          {pInfo.path}
                        </div>
                      </div>
                    </div>

                    {/* 状态徽章与删除 */}
                    <div className="flex items-center gap-2 flex-shrink-0">
                      {!pInfo.exists ? (
                        <span className="px-1.5 py-0.5 bg-red-500/10 border border-red-500/20 text-red-500 text-[8px] font-semibold rounded-md">{t("pathenv.badgeMissing")}</span>
                      ) : hasConflicts ? (
                        <span className="px-1.5 py-0.5 bg-yellow-500/10 border border-yellow-500/20 text-yellow-500 text-[8px] font-semibold rounded-md flex items-center gap-0.5">
                          <AlertTriangle className="w-2.5 h-2.5" />
                          {t("pathenv.badgeConflict", { count: conflicts.length })}
                        </span>
                      ) : (
                        <span className="px-1.5 py-0.5 bg-slate-800 border border-slate-700 text-slate-400 text-[8px] font-semibold rounded-md">{t("pathenv.badgeOk")}</span>
                      )}

                      <button
                        onClick={(e) => { e.stopPropagation(); handleDelete(index); }}
                        className="p-1 text-slate-400 hover:text-red-400 hover:bg-red-500/10 rounded transition-all cursor-pointer opacity-0 group-hover:opacity-100"
                        title={t("pathenv.delTitle")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>

        {/* 右栏：当前路径细节与可执行文件详情 */}
        <div className="w-[45%] bg-slate-900/20 flex flex-col min-h-0 overflow-y-auto p-4 border-l border-white/5">
          {selectedPathInfo ? (
            <div className="flex-grow flex flex-col min-h-0">
              <div className="flex items-center gap-1.5 text-tiny text-blue-400 font-semibold mb-1">
                <Folder className="w-3.5 h-3.5" />
                {selectedPathInfo.source === "HKCU" ? t("pathenv.detailHkcu") : t("pathenv.detailHklm")}
              </div>
              <h3 className="text-body font-bold text-slate-200 break-all mb-4 bg-slate-900 border border-white/5 p-2.5 rounded-ctl select-all">
                {selectedPathInfo.path}
              </h3>

              {!selectedPathInfo.exists ? (
                <div className="flex-1 flex flex-col items-center justify-center p-8 border border-dashed border-red-500/20 rounded-card bg-red-500/5 text-center">
                  <AlertTriangle className="w-8 h-8 text-red-500 mb-2" />
                  <span className="text-caption font-bold text-red-400">{t("pathenv.dirMissing")}</span>
                  <span className="text-micro text-slate-500 mt-1 max-w-[200px]">{t("pathenv.dirMissingHint")}</span>
                </div>
              ) : selectedPathInfo.executables.length === 0 ? (
                <div className="flex-1 flex flex-col items-center justify-center p-8 border border-dashed border-white/5 rounded-card bg-white/5 text-center">
                  <Folder className="w-8 h-8 text-slate-600 mb-2" />
                  <span className="text-caption font-bold text-slate-400">{t("pathenv.noExec")}</span>
                  <span className="text-micro text-slate-500 mt-1 max-w-[200px]">{t("pathenv.noExecHint")}</span>
                </div>
              ) : (
                <div className="flex-1 flex flex-col min-h-0">
                  <div className="text-caption font-bold text-slate-400 mb-2 flex items-center justify-between">
                    <span>{t("pathenv.execList", { count: selectedPathInfo.executables.length })}</span>
                    {selectedConflicts.length > 0 && (
                      <span className="text-yellow-500 text-tiny font-medium flex items-center gap-1">
                        <AlertTriangle className="w-3.5 h-3.5" />
                        {t("pathenv.conflictCount", { count: selectedConflicts.length })}
                      </span>
                    )}
                  </div>
                  
                  <div className="flex-1 min-h-0 overflow-y-auto space-y-1.5 pr-1">
                    {selectedPathInfo.executables.map((exe) => {
                      const exeLower = exe.toLowerCase();
                      const otherPaths = conflictMap[exeLower] 
                        ? conflictMap[exeLower].filter((p) => p !== selectedPathInfo.path)
                        : [];
                      const isConflict = otherPaths.length > 0;

                      return (
                        <div
                          key={exe}
                          className={`p-2.5 rounded-ctl border text-[10.5px] transition-all ${
                            isConflict
                              ? "bg-yellow-500/5 border-yellow-500/25 hover:bg-yellow-500/10"
                              : "bg-slate-900/60 border-white/5 hover:bg-slate-900"
                          }`}
                        >
                          <div className="flex items-center justify-between">
                            <span className={`font-mono font-medium ${isConflict ? "text-yellow-400" : "text-slate-300"}`}>
                              {exe}
                            </span>
                            {isConflict && (
                              <span className="px-1.5 py-0.5 bg-yellow-500/10 border border-yellow-500/20 text-yellow-500 text-[8px] font-bold rounded">
                                {t("pathenv.overwriteConflict")}
                              </span>
                            )}
                          </div>
                          
                          {isConflict && (
                            <div className="mt-1.5 pt-1.5 border-t border-yellow-500/10 text-[9.5px] text-slate-400">
                              <div className="flex items-center gap-1 font-semibold text-yellow-500/80 mb-1">
                                <Info className="w-3 h-3" />
                                {t("pathenv.conflictPathHint")}
                              </div>
                              <ul className="list-disc pl-3.5 space-y-0.5 font-mono">
                                {otherPaths.map((op, idx) => (
                                  <li key={idx} className="break-all">
                                    {op}
                                  </li>
                                ))}
                              </ul>
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          ) : (
            <div className="flex-grow flex flex-col items-center justify-center p-8 text-center text-slate-500">
              <Folder className="w-10 h-10 text-slate-700 mb-2 animate-pulse" />
              <span className="text-caption">{t("pathenv.selectHint")}</span>
            </div>
          )}
        </div>
      </fieldset>
    </div>
  );
}
