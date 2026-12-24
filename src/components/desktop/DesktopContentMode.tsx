import { useTranslation } from "react-i18next";

/** 桌面显示内容：仅组件，或组件与系统原桌面图标同时显示。`value` 为 null 表示尚未读到设置。 */
export default function DesktopContentMode({ value, disabled, onChange }: {
  value: boolean | null;
  disabled: boolean;
  onChange: (showNativeIcons: boolean) => void;
}) {
  const { t } = useTranslation();
  const options = [
    { show: false, title: t("desktop.contentWidgetsOnly"), hint: t("desktop.contentWidgetsOnlyHint") },
    { show: true, title: t("desktop.contentBoth"), hint: t("desktop.contentBothHint") },
  ];
  return (
    <div className="mt-3 border-t border-white/5 pt-3">
      <div className="text-caption font-semibold text-slate-200">{t("desktop.contentTitle")}</div>
      <div role="radiogroup" aria-label={t("desktop.contentTitle")} className="mt-2 grid gap-2 sm:grid-cols-2">
        {options.map(({ show, title, hint }) => (
          <button
            key={title}
            type="button"
            role="radio"
            aria-checked={value === show}
            disabled={disabled}
            onClick={() => value !== show && onChange(show)}
            className={`rounded-card border px-3 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
              value === show
                ? "border-[var(--module-accent)] bg-[var(--module-accent)]/10"
                : "border-white/10 bg-white/[0.02] hover:border-white/20 hover:bg-white/[0.05]"
            }`}
          >
            <span className="block text-caption font-medium text-slate-200">{title}</span>
            <span className="block text-tiny text-slate-500">{hint}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
