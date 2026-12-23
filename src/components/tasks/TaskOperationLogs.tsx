import { useTranslation } from "react-i18next";
import { History } from "lucide-react";
import { formatDateTime, type TaskOperationLog } from "./types";

function actionDotClass(action: string): string {
  if (action === "create" || action === "status_change") return "bg-emerald-400";
  if (action.startsWith("note_")) return "bg-amber-400";
  if (action.startsWith("contact_")) return "bg-violet-400";
  if (action.startsWith("attachment_")) return "bg-sky-400";
  return "bg-slate-400";
}

export function TaskOperationLogs({ logs }: { logs: TaskOperationLog[] }) {
  const { t } = useTranslation();

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.02] p-3.5">
      <div className="mb-3 flex items-center gap-2">
        <History className="h-4 w-4 text-slate-400" />
        <h3 className="text-body font-semibold text-slate-100">{t("taskPlan.logsTitle")}</h3>
        <span className="rounded bg-white/10 px-1.5 text-micro text-slate-300">{logs.length}</span>
      </div>

      {logs.length === 0 ? (
        <div className="py-2 text-tiny text-slate-500">{t("taskPlan.logsEmpty")}</div>
      ) : (
        <ol className="space-y-0">
          {logs.map((log, index) => (
            <li key={log.id} className="relative flex gap-3 pb-3 last:pb-0">
              {index < logs.length - 1 && (
                <span className="absolute left-[4px] top-3 bottom-0 w-px bg-white/10" aria-hidden="true" />
              )}
              <span className={`mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full ${actionDotClass(log.action)}`} />
              <div className="min-w-0 flex-1">
                <div className="break-words text-caption leading-snug text-slate-200">{log.detail}</div>
                <div className="mt-0.5 text-micro tabular-nums text-slate-500">{formatDateTime(log.createdAt)}</div>
              </div>
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}
