import { useTranslation } from "react-i18next";
import { FolderOpen, RefreshCw, Search } from "lucide-react";

interface Props {
  search: string;
  onSearchChange: (value: string) => void;
  onRefresh: () => void;
  onOpenDesktopDir: () => void;
}

/** 容器工具栏：搜索、打开桌面文件夹与刷新桌面项列表。 */
export default function ContainerToolbar({
  search,
  onSearchChange,
  onRefresh,
  onOpenDesktopDir,
}: Props) {
  const { t } = useTranslation();
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <div className="relative min-w-0 flex-1">
        <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
        <input
          value={search}
          onChange={(event) => onSearchChange(event.target.value)}
          placeholder={t("desktop.container.searchPlaceholder")}
          className="ui-input h-7 w-full pl-7 pr-2 text-tiny"
        />
      </div>
      <button
        type="button"
        title={t("desktop.openDesktopFolder")}
        aria-label={t("desktop.openDesktopFolder")}
        onClick={onOpenDesktopDir}
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
      >
        <FolderOpen className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        title={t("desktop.container.refresh")}
        aria-label={t("desktop.container.refresh")}
        onClick={onRefresh}
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
      >
        <RefreshCw className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}
