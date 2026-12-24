import { useTranslation } from "react-i18next";
import { RotateCcw } from "lucide-react";
import { HotkeyRecorder } from "../shared/HotkeyRecorder";
import { toast } from "../shared/Toast";
import {
  SHORTCUT_DEFINITIONS,
  bindingFor,
  findShortcutConflict,
  hasShortcutOverride,
  isReservedShortcut,
  normalizeHotkey,
  type ShortcutActionId,
  type ShortcutGroup,
  type ShortcutOverrides,
} from "./screenshotShortcuts";

interface ScreenshotShortcutSettingsProps {
  overrides: ShortcutOverrides;
  disabled?: boolean;
  onChange: (next: ShortcutOverrides) => void;
}

const GROUP_ORDER: ShortcutGroup[] = ["tools", "edit", "capture", "picker"];
const GROUP_LABELS: Record<ShortcutGroup, string> = {
  tools: "screenshot.shortcutGroupTools",
  edit: "screenshot.shortcutGroupEdit",
  capture: "screenshot.shortcutGroupCapture",
  picker: "screenshot.shortcutGroupPicker",
};

/** 截图模块内快捷键设置：按分组列出全部可改绑动作，支持单项重置/禁用与一键恢复默认。 */
export default function ScreenshotShortcutSettings({
  overrides,
  disabled,
  onChange,
}: ScreenshotShortcutSettingsProps) {
  const { t } = useTranslation();
  const hasCustom = Object.keys(overrides).length > 0;

  const handleChange = (id: ShortcutActionId, value: string) => {
    const next: ShortcutOverrides = { ...overrides };
    if (!value) {
      // 清除 = 禁用该快捷键（与「缺省用默认键位」区分）。
      next[id] = "";
      onChange(next);
      return;
    }
    const normalized = normalizeHotkey(value);
    if (!normalized) return;
    if (isReservedShortcut(normalized)) {
      toast(t("screenshot.shortcutReserved"), "err");
      return;
    }
    const conflict = findShortcutConflict(overrides, id, normalized);
    if (conflict) {
      const other = SHORTCUT_DEFINITIONS.find((def) => def.id === conflict);
      toast(
        t("screenshot.shortcutConflict", { action: other ? t(other.labelKey) : conflict }),
        "err",
      );
      return;
    }
    next[id] = normalized;
    onChange(next);
  };

  const resetOne = (id: ShortcutActionId) => {
    const next: ShortcutOverrides = { ...overrides };
    delete next[id];
    onChange(next);
  };

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="text-body text-slate-200">{t("screenshot.shortcuts")}</p>
          <p className="text-tiny text-slate-500">{t("screenshot.shortcutsHint")}</p>
        </div>
        <button
          type="button"
          disabled={disabled || !hasCustom}
          onClick={() => onChange({})}
          className="ui-btn px-2.5 h-8 text-caption disabled:opacity-40 disabled:cursor-default"
        >
          {t("screenshot.shortcutsResetAll")}
        </button>
      </div>
      <div className="grid gap-2.5 md:grid-cols-2">
        {GROUP_ORDER.map((group) => {
          const defs = SHORTCUT_DEFINITIONS.filter((def) => def.group === group);
          if (defs.length === 0) return null;
          return (
            <div data-ctx-row
              key={group}
              className="rounded-lg border border-white/10 bg-black/20 p-2.5 space-y-1.5"
            >
              <p className="text-caption font-semibold text-slate-300">{t(GROUP_LABELS[group])}</p>
              {defs.map((def) => {
                const binding = bindingFor(overrides, def.id);
                const overridden = hasShortcutOverride(overrides, def.id);
                return (
                  <div data-ctx-row key={def.id} className="flex items-center justify-between gap-2">
                    <span className="flex min-w-0 items-center gap-1.5 text-caption text-slate-300">
                      <span className="truncate">{t(def.labelKey)}</span>
                      {overridden && !binding && (
                        <span className="shrink-0 text-micro text-amber-300">
                          {t("screenshot.shortcutDisabled")}
                        </span>
                      )}
                    </span>
                    <div className="flex shrink-0 items-center gap-1">
                      {overridden && (
                        <button
                          type="button"
                          disabled={disabled}
                          title={t("screenshot.shortcutResetOne")}
                          aria-label={t("screenshot.shortcutResetOne")}
                          onClick={() => resetOne(def.id)}
                          className="p-1.5 rounded-md text-slate-500 hover:text-slate-200 hover:bg-white/10 cursor-pointer disabled:opacity-40"
                        >
                          <RotateCcw className="w-3 h-3" />
                        </button>
                      )}
                      <HotkeyRecorder
                        value={binding}
                        disabled={disabled}
                        clearTitle={t("screenshot.shortcutClear")}
                        onChange={(value) => handleChange(def.id, value)}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
      <p className="text-micro text-slate-500">{t("screenshot.shortcutsFixedHint")}</p>
    </div>
  );
}
