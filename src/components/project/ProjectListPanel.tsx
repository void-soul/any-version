import { reportInvokeError } from "../../utils/invokeOrReport";

import { useTranslation } from "react-i18next";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, RefreshCw, KeyRound } from "lucide-react";
import type { ProjectStatus, ProjectCategory } from "./types";
import { categoryLabel } from "./types";
import { formatVersionLabel } from "./versionLabel";
import VexEmptyState from "../VexEmptyState";
import { GithubTokenDialog } from "./GithubTokenDialog";

const FILTERS: Array<{ key: ProjectCategory | "all"; labelKey: string }> = [
  { key: "all", labelKey: "projlist.filterAll" },
  { key: "language", labelKey: "projlist.filterLanguage" },
  { key: "tool", labelKey: "projlist.filterTool" },
  { key: "service", labelKey: "projlist.filterService" },
];

interface Props {
  projects: ProjectStatus[];
  selectedId: string | null;
  onSelect: (p: ProjectStatus) => void;
  search: string;
  onSearchChange: (v: string) => void;
  filter: ProjectCategory | "all";
  onFilterChange: (f: ProjectCategory | "all") => void;
  loading: boolean;
  onRefresh?: () => void;
}

export default function ProjectListPanel({
  projects, selectedId, onSelect, search, onSearchChange,
  filter, onFilterChange, loading, onRefresh,
}: Props) {
  const { t } = useTranslation();
  const [tokenDialogOpen, setTokenDialogOpen] = useState(false);
  const [tokenSet, setTokenSet] = useState(false);

  useEffect(() => {
    invoke<string>("project_get_github_token")
      .then((v) => setTokenSet(!!v))
      .catch((e) => { reportInvokeError(e, "src/components/project/ProjectListPanel.tsx:41"); });
  }, []);

  const filtered = projects.filter((p) => {
    if (filter !== "all" && p.category !== filter) return false;
    if (search && !p.display_name.toLowerCase().includes(search.toLowerCase())) return false;
    return true;
  });

  return (
    <div className="flex flex-col h-full overflow-hidden">
      <div className="p-2.5 border-b border-white/5 space-y-1.5 bg-white/[0.02] flex-shrink-0">
        <div className="flex items-center gap-1.5">
          <div className="relative flex-1">
            <Search className="absolute left-2 top-1/2 -translate-y-1/2 w-3 h-3 text-slate-500" />
            <input
              type="text"
              placeholder={t("projlist.searchPh")}
              value={search}
              onChange={(e) => onSearchChange(e.target.value)}
              aria-label={t("projlist.searchPh")}
              className="ui-input w-full h-9 pl-7 pr-2"
            />
          </div>
          <button
            onClick={() => setTokenDialogOpen(true)}
            className={`p-1 rounded cursor-pointer flex-shrink-0 ${
              tokenSet
                ? "text-emerald-400 hover:text-emerald-300"
                : "text-slate-500 hover:text-slate-300"
            } hover:bg-white/10`}
            title={t("projlist.githubTokenTitle") + (tokenSet ? ` (${t("projlist.githubTokenSet")})` : "")}
          >
            <KeyRound className="w-3 h-3" />
          </button>
          {onRefresh && (
            <button onClick={onRefresh} disabled={loading}
              aria-label={t("common.refresh")}
              className="ui-icon-btn w-8 h-8 flex-shrink-0"
              title={t("common.refresh")}>
              <RefreshCw className={`w-3 h-3 ${loading ? "animate-spin" : ""}`} />
            </button>
          )}
        </div>
        <div className="flex gap-1">
          {FILTERS.map((f) => (
            <button key={f.key} onClick={() => onFilterChange(f.key)}
              className={`flex-1 py-0.5 rounded text-caption font-semibold transition-all cursor-pointer ${
                filter === f.key ? "bg-[var(--module-accent)] text-white" : "bg-white/5 text-slate-400 hover:text-slate-200"
              }`}>
              {t(f.labelKey)}
            </button>
          ))}
        </div>
      </div>

      <div className="flex-1 overflow-y-auto">
        {loading ? (
          <div className="p-6 text-center text-slate-500 text-caption">{t("projlist.loading")}</div>
        ) : filtered.length === 0 ? (
          <VexEmptyState
            title={t("projlist.noMatch")}
            tick={t("projlist.noMatchTick")}
            avatarSize={38}
            className="!py-12"
          />
        ) : (
          filtered.map((p) => {
            const isSelected = selectedId === p.id;
            return (
              <div key={p.id} onClick={() => onSelect(p)}
                className={`relative px-2.5 py-[var(--density-py)] flex items-center justify-between cursor-pointer transition-all border-b border-white/[0.03] ${
                  isSelected ? "bg-[var(--module-accent-soft)] border-l-2 border-l-[var(--module-accent)]"
                    : "hover:bg-white/[0.03] border-l-2 border-l-transparent"
                }`}>
                <div className="flex-1 min-w-0 flex items-center gap-2">
                  <span className={`flex-shrink-0 w-5 h-5 rounded-full flex items-center justify-center text-tiny font-bold ${
                    p.managed 
                      ? p.is_simple_managed 
                        ? "bg-amber-500/15 text-amber-400" 
                        : "bg-emerald-500/15 text-emerald-400" 
                      : "bg-slate-500/10 text-slate-500"
                  }`}>
                    {p.managed ? "✓" : "✗"}
                  </span>
                  <div className="min-w-0 flex items-center gap-1">
                    <span className={`font-semibold text-caption truncate ${
                      p.managed 
                        ? p.is_simple_managed 
                          ? "text-amber-100/90" 
                          : "text-emerald-100" 
                        : "text-white"
                    }`}>
                      {p.display_name}
                    </span>
                    <span className={`flex-shrink-0 px-1 py-px rounded text-[7px] font-semibold border ${
                      p.category === "language" ? "bg-blue-500/10 text-blue-400 border-blue-500/20"
                        : p.category === "tool" ? "bg-amber-500/10 text-amber-400 border-amber-500/20"
                        : p.category === "ai_tool" ? "bg-violet-500/10 text-[var(--module-accent)] border-violet-500/20"
                        : "bg-[var(--module-accent-soft)] text-[var(--module-accent)] border-[var(--module-accent-ring)]"
                    }`}>
                      {categoryLabel(p.category)}
                    </span>
                  </div>
                </div>
                <div className="flex-shrink-0 ml-2 relative z-10 flex items-center gap-1">
                  {(p.category === "service" || p.service_status) && p.service_status?.running && (
                    <span
                      className={`px-1.5 py-px rounded text-micro font-semibold border ${
                        p.service_status.external || p.service_status.status === "external_running"
                          ? "bg-sky-500/10 text-sky-300 border-sky-500/20"
                          : "bg-emerald-500/10 text-emerald-400 border-emerald-500/20"
                      }`}
                      title={p.service_status.external ? t("projlist.externalRunning") : t("projlist.serviceRunning")}
                    >
                      {p.service_status.external ? t("projlist.externalRun") : t("projlist.running")}
                    </span>
                  )}
                  {p.installed ? (
                    p.active_version ? (
                      <span className="px-1.5 py-px rounded text-micro font-mono font-bold bg-emerald-500/15 text-emerald-400 border border-emerald-500/25">
                        {formatVersionLabel(p.active_version)}
                      </span>
                    ) : (
                      <span className="px-1.5 py-px rounded text-micro font-semibold bg-emerald-500/10 text-emerald-400 border border-emerald-500/20">{t("projlist.installed")}</span>
                    )
                  ) : (
                    <span className="px-1.5 py-px rounded text-micro font-semibold bg-red-500/10 text-red-400 border border-red-500/20">{t("projlist.notInstalled")}</span>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* GitHub Token 设置弹框（说明 + 三步引导） */}
      <GithubTokenDialog
        open={tokenDialogOpen}
        onClose={() => setTokenDialogOpen(false)}
        onSaved={(has) => setTokenSet(has)}
      />
    </div>
  );
}
