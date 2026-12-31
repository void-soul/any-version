import { ExternalLink, GitBranch } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import { reportInvokeError } from "../utils/invokeOrReport";
import { REPO_LABEL, REPO_URL } from "../utils/githubRelease";

export function GitHubRepoLink() {
  const { t } = useTranslation();
  const handleOpen = () => {
    openUrl(REPO_URL).catch((err) =>
      reportInvokeError(err, {
        context: "settings.githubRepo.openUrl",
        notify: true,
        message: t("settings.openRepoFailed"),
      }),
    );
  };
  return (
    <div className="pt-3 border-t border-white/5">
      <button
        type="button"
        onClick={handleOpen}
        className="group flex items-center gap-2 min-w-0 text-tiny text-slate-400 hover:text-slate-200 transition cursor-pointer"
      >
        <GitBranch className="w-3.5 h-3.5 text-slate-500 group-hover:text-slate-200 flex-shrink-0" />
        <span className="flex-shrink-0">{t("settings.githubRepo")}</span>
        <span className="font-mono text-slate-500 group-hover:text-slate-300 truncate">{REPO_LABEL}</span>
        <ExternalLink className="w-3 h-3 text-slate-600 group-hover:text-slate-300 flex-shrink-0" />
      </button>
    </div>
  );
}
