import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { FlaskConical, RefreshCw } from "lucide-react";
import { desktopApi, type WidgetProps } from "./desktopApi";
import type { ApiHistoryEntry, ApiProject } from "../api/types";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { formatMoment, openModuleSafely } from "./widgetUtils";

const METHOD_CLASS: Record<string, string> = {
  GET: "bg-emerald-500/15 text-emerald-300",
  POST: "bg-amber-500/15 text-amber-300",
  PUT: "bg-sky-500/15 text-sky-300",
  PATCH: "bg-violet-500/15 text-violet-300",
  DELETE: "bg-rose-500/15 text-rose-300",
};

/** API 小组件：切换项目并展示最近请求历史，点击打开 API 模块。 */
export default function ApiHistoryWidget({ widget }: WidgetProps) {
  const { t } = useTranslation();
  const [projects, setProjects] = useState<ApiProject[]>([]);
  const [history, setHistory] = useState<ApiHistoryEntry[]>([]);
  const [selectedId, setSelectedId] = useState(() =>
    typeof widget.config.projectId === "string" ? widget.config.projectId : "",
  );
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const activeProjectId = useMemo(() => {
    if (projects.length === 0) return "";
    return projects.some((project) => project.id === selectedId) ? selectedId : projects[0].id;
  }, [projects, selectedId]);

  const loadProjects = useCallback(() => {
    invoke<ApiProject[]>("api_list_projects")
      .then((list) => {
        setProjects(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.apiHistory.projects");
      })
      .finally(() => setLoading(false));
  }, []);

  const loadHistory = useCallback(() => {
    if (!activeProjectId) {
      setHistory([]);
      return;
    }
    invoke<ApiHistoryEntry[]>("api_list_history", { projectId: activeProjectId })
      .then((list) => setHistory(list))
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.apiHistory.history");
      });
  }, [activeProjectId]);

  useVisibleInterval(loadProjects, 30000);

  useEffect(() => {
    loadHistory();
  }, [loadHistory]);

  const changeProject = (next: string) => {
    setSelectedId(next);
    desktopApi
      .updateWidgetConfig(widget.id, { ...widget.config, projectId: next })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.apiHistory.saveProject",
          notify: true,
          message: t("desktop.saveFailed"),
        }),
      );
  };

  const openApi = () =>
    openModuleSafely("api", "desktop.apiHistory.open", t("desktop.openModuleFailed"));

  return (
    <div className="flex h-full min-h-0 flex-col gap-1.5 px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 pt-1.5">
        <select
          aria-label={t("desktop.apiHistory.project")}
          value={activeProjectId}
          onChange={(event) => changeProject(event.target.value)}
          disabled={projects.length === 0}
          className="ui-input h-7 min-w-0 flex-1 px-1.5 text-tiny disabled:opacity-50"
        >
          {projects.length === 0 ? (
            <option value="">{t("desktop.apiHistory.noProjects")}</option>
          ) : (
            projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.name || project.id}
              </option>
            ))
          )}
        </select>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={() => {
            loadProjects();
            loadHistory();
          }}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && projects.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.apiHistory.loadFailed")}
          </div>
        ) : loading && projects.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : projects.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <FlaskConical className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.apiHistory.noProjects")}</div>
            <button type="button" onClick={openApi} className="ui-btn h-7 px-2.5 text-tiny">
              {t("desktop.apiHistory.open")}
            </button>
          </div>
        ) : history.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.apiHistory.noHistory")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {history.slice(0, 30).map((entry) => {
              const method = entry.method.toUpperCase();
              const createdAt = Date.parse(entry.created_at);
              return (
                <button
                  key={entry.id}
                  type="button"
                  onClick={openApi}
                  title={entry.url}
                  className="flex w-full items-center gap-1.5 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5"
                >
                  <span
                    className={`w-12 shrink-0 rounded px-1 text-center text-micro font-semibold ${
                      METHOD_CLASS[method] ?? "bg-white/10 text-slate-300"
                    }`}
                  >
                    {method}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-caption text-slate-200">
                      {entry.name || entry.url}
                    </span>
                    <span className="block truncate text-micro text-slate-500">
                      {Number.isNaN(createdAt) ? "" : formatMoment(createdAt)}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
