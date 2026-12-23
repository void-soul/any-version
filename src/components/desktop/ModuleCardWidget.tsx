import { useTranslation } from "react-i18next";
import { ArrowUpRight } from "lucide-react";
import { MODULE_CATALOG_MAP, moduleLabel } from "../../moduleCatalog";
import { desktopApi, type WidgetProps } from "./desktopApi";
import { reportInvokeError } from "../../utils/invokeOrReport";

/** 通用模块卡：展示模块图标与名称，点击打开主窗口对应模块。 */
export default function ModuleCardWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const moduleId = widget.moduleId ?? "";
  const meta = MODULE_CATALOG_MAP[moduleId];
  if (!meta) {
    return (
      <div className="flex h-full w-full items-center justify-center px-3 text-caption text-slate-500">
        {t("desktop.moduleCardInvalid")}
      </div>
    );
  }
  const Icon = meta.icon;
  const open = () => {
    desktopApi.openModule(moduleId).catch((err) =>
      reportInvokeError(err, {
        context: "desktop.openModule",
        notify: true,
        message: t("desktop.openModuleFailed"),
      }),
    );
  };
  return (
    <button
      type="button"
      onClick={open}
      className="group flex h-full w-full flex-col items-center justify-center gap-1.5 px-3 py-2 text-center transition-colors hover:bg-white/5"
      style={{ background: `linear-gradient(160deg, ${meta.color}24, transparent 72%)` }}
    >
      <span
        className="flex h-10 w-10 items-center justify-center rounded-ctl"
        style={{ backgroundColor: `${meta.color}26`, color: meta.color }}
      >
        <Icon className="h-5 w-5" />
      </span>
      <span className="max-w-full truncate text-title font-semibold text-slate-100">
        {moduleLabel(moduleId)}
      </span>
      <span className="flex items-center gap-1 text-tiny text-slate-500 transition-colors group-hover:text-slate-300">
        {t("desktop.openModule")}
        <ArrowUpRight className="h-3 w-3" />
      </span>
    </button>
  );
}
