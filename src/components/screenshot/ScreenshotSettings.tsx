import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { FolderOpen } from "lucide-react";
import { HotkeyRecorder } from "../shared/HotkeyRecorder";
import { SettingsRow, SettingsSwitch } from "../shared/ModuleSettings";
import { toast } from "../shared/Toast";
import { loadAppSettings, patchAppSettings } from "../../services/appSettings";
import type { AppSettings, AppSettingsPatch } from "../../contracts/appSettings";
import { getDataDir, getOcrStatus, type ScreenshotOcrStatus } from "./api";
import { defaultScreenshotDir } from "./savePath";
import ScreenshotShortcutSettings from "./ScreenshotShortcutSettings";
import type { ShortcutOverrides } from "./screenshotShortcuts";

interface ScreenshotSettingsProps {
  /** 当前快捷键变化时通知外层（用于在「开始截图」按钮上显示键帽）。 */
  onHotkeyChange?: (hotkey: string) => void;
}

type OcrEngine = "offline" | "system";

function normalizeEngine(value: string | undefined): OcrEngine {
  return value === "system" ? "system" : "offline";
}

/** 截图模块内的设置：全局快捷键、保存目录、复制/保存后关闭、OCR 引擎与模块内快捷键（写入应用设置，即时生效）。 */
export default function ScreenshotSettings({ onHotkeyChange }: ScreenshotSettingsProps) {
  const { t } = useTranslation();
  const [hotkey, setHotkey] = useState("");
  const [saveDir, setSaveDir] = useState("");
  const [dataDir, setDataDir] = useState("");
  const [closeAfterCopy, setCloseAfterCopy] = useState(false);
  const [closeAfterSave, setCloseAfterSave] = useState(false);
  const [ocrEngine, setOcrEngine] = useState<OcrEngine>("offline");
  const [ocrStatus, setOcrStatus] = useState<ScreenshotOcrStatus | null>(null);
  const [shortcuts, setShortcuts] = useState<ShortcutOverrides>({});
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const mountedRef = useRef(true);
  const gateRef = useRef(false);
  const storedDirRef = useRef("");
  const hotkeyCallbackRef = useRef(onHotkeyChange);
  hotkeyCallbackRef.current = onHotkeyChange;

  const applySettings = (settings: AppSettings) => {
    const nextHotkey = settings.screenshotHotkey ?? "";
    const nextDir = settings.screenshotSaveDir ?? "";
    setHotkey(nextHotkey);
    setSaveDir(nextDir);
    storedDirRef.current = nextDir;
    setCloseAfterCopy(settings.screenshotCloseAfterCopy === true);
    setCloseAfterSave(settings.screenshotCloseAfterSave === true);
    setOcrEngine(normalizeEngine(settings.screenshotOcrEngine));
    setShortcuts(settings.screenshotShortcuts ?? {});
    hotkeyCallbackRef.current?.(nextHotkey);
  };

  useEffect(() => {
    mountedRef.current = true;
    loadAppSettings()
      .then((settings) => {
        if (!mountedRef.current) return;
        applySettings(settings);
        setLoaded(true);
      })
      .catch((err) => {
        if (mountedRef.current) {
          console.error("[screenshot] 读取截图设置失败", err);
          toast(String(err), "err");
        }
      });
    getDataDir()
      .then((dir) => {
        if (mountedRef.current) setDataDir(dir);
      })
      .catch((err) => {
        console.warn("[screenshot] 读取数据目录失败", err);
      });
    getOcrStatus()
      .then((status) => {
        if (mountedRef.current) setOcrStatus(status);
      })
      .catch((err) => {
        console.error("[screenshot] 读取离线 OCR 状态失败", err);
      });
    return () => {
      mountedRef.current = false;
    };
    // 仅首次挂载读取一次设置
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const save = async (patch: AppSettingsPatch) => {
    if (gateRef.current) return;
    gateRef.current = true;
    setBusy(true);
    try {
      const saved = await patchAppSettings(patch);
      if (mountedRef.current) applySettings(saved);
      toast(t("screenshot.settingsSaved"), "ok");
    } catch (err) {
      console.error("[screenshot] 保存截图设置失败", err);
      toast(String(err), "err");
    } finally {
      gateRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const pickFolder = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, title: t("screenshot.chooseSaveDir") });
      if (typeof selected === "string") {
        await save({ screenshotSaveDir: selected });
      }
    } catch (err) {
      console.error("[screenshot] 选择保存目录失败", err);
      toast(String(err), "err");
    }
  };

  const defaultDir = dataDir ? defaultScreenshotDir(dataDir) : "";
  const effectiveDir = saveDir.trim() || defaultDir;

  const openSaveDir = async () => {
    if (!effectiveDir) return;
    try {
      const { openPath } = await import("@tauri-apps/plugin-opener");
      await openPath(effectiveDir);
    } catch (err) {
      console.error("[screenshot] 打开保存目录失败", err);
      toast(String(err), "err");
    }
  };

  const engineOption = (option: OcrEngine, label: string) => (
    <button
      type="button"
      aria-pressed={ocrEngine === option}
      disabled={!loaded || busy}
      onClick={() => {
        if (ocrEngine !== option) void save({ screenshotOcrEngine: option });
      }}
      className={`h-8 px-3 rounded-md border text-caption cursor-pointer transition disabled:opacity-50 disabled:cursor-not-allowed ${
        ocrEngine === option
          ? "border-sky-400/60 bg-sky-500/20 text-sky-200"
          : "border-white/10 bg-white/5 text-slate-300 hover:bg-white/10"
      }`}
    >
      {label}
    </button>
  );

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.03] p-3 space-y-4">
      <div className="grid gap-3 md:grid-cols-2">
        <div className="space-y-1.5">
          <p className="text-body text-slate-200">{t("screenshot.hotkey")}</p>
          <p className="text-tiny text-slate-500">{t("screenshot.hotkeyHint")}</p>
          <HotkeyRecorder
            value={hotkey}
            disabled={!loaded || busy}
            onChange={(value) => void save({ screenshotHotkey: value })}
            clearTitle={t("settings.clearHotkey")}
          />
        </div>
        <div className="space-y-1.5">
          <p className="text-body text-slate-200">{t("screenshot.saveDir")}</p>
          <p className="text-tiny text-slate-500">{t("screenshot.saveDirHint")}</p>
          <div className="flex items-center gap-1.5">
            <input
              type="text"
              value={saveDir}
              disabled={!loaded || busy}
              placeholder={defaultDir || t("screenshot.saveDirPlaceholder")}
              onChange={(event) => setSaveDir(event.target.value)}
              onBlur={() => {
                if (!loaded || busy) return;
                const trimmed = saveDir.trim();
                if (trimmed !== storedDirRef.current) void save({ screenshotSaveDir: trimmed });
              }}
              className="ui-input flex-1 min-w-0 h-9 px-2.5 placeholder-slate-500"
            />
            <button
              type="button"
              title={t("screenshot.chooseSaveDir")}
              aria-label={t("screenshot.chooseSaveDir")}
              disabled={!loaded || busy}
              onClick={() => void pickFolder()}
              className="ui-btn px-3 h-9"
            >
              <FolderOpen className="w-4 h-4" />
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-tiny text-slate-500">
            <span className="min-w-0 flex-1 truncate font-mono" title={effectiveDir}>
              {t("screenshot.saveDirCurrent", {
                path: effectiveDir || t("screenshot.saveDirPlaceholder"),
              })}
            </span>
            <button
              type="button"
              disabled={!loaded || busy || !saveDir.trim()}
              onClick={() => void save({ screenshotSaveDir: "" })}
              className="ui-btn px-2 h-7 text-tiny"
            >
              {t("screenshot.saveDirReset")}
            </button>
            <button
              type="button"
              disabled={!loaded || busy || !effectiveDir}
              onClick={() => void openSaveDir()}
              className="ui-btn px-2 h-7 text-tiny"
            >
              {t("screenshot.saveDirOpen")}
            </button>
          </div>
        </div>
      </div>

      <div className="space-y-2 border-t border-white/10 pt-3">
        <SettingsRow label={t("screenshot.closeAfterCopy")} hint={t("screenshot.closeAfterCopyHint")}>
          <SettingsSwitch
            checked={closeAfterCopy}
            disabled={!loaded || busy}
            onChange={(next) => void save({ screenshotCloseAfterCopy: next })}
          />
        </SettingsRow>
        <SettingsRow label={t("screenshot.closeAfterSave")} hint={t("screenshot.closeAfterSaveHint")}>
          <SettingsSwitch
            checked={closeAfterSave}
            disabled={!loaded || busy}
            onChange={(next) => void save({ screenshotCloseAfterSave: next })}
          />
        </SettingsRow>
      </div>

      <div className="space-y-2 border-t border-white/10 pt-3">
        <div>
          <p className="text-body text-slate-200">{t("screenshot.ocrEngine")}</p>
          <p className="text-tiny text-slate-500">{t("screenshot.ocrEngineHint")}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          {engineOption("offline", t("screenshot.ocrEngineOfflineOption"))}
          {engineOption("system", t("screenshot.ocrEngineSystemOption"))}
        </div>
        {ocrStatus && (
          <p
            className={`text-tiny break-all ${ocrStatus.ready ? "text-emerald-300/90" : "text-amber-300/90"}`}
          >
            {ocrStatus.ready ? t("screenshot.ocrStatusReady") : t("screenshot.ocrStatusMissing")}{" "}
            <code className="font-mono text-slate-500">{ocrStatus.dir}</code>
          </p>
        )}
      </div>

      <div className="border-t border-white/10 pt-3">
        <ScreenshotShortcutSettings
          overrides={shortcuts}
          disabled={!loaded || busy}
          onChange={(next) => void save({ screenshotShortcuts: next })}
        />
      </div>
    </section>
  );
}
