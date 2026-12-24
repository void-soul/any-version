import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Plus, UserCheck, Users, X } from "lucide-react";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { tasksApi, type ContactRole, type TaskContact } from "./types";

interface TaskContactsSectionProps {
  taskId: string;
  contacts: TaskContact[];
  onChanged: () => void;
}

export function TaskContactsSection({ taskId, contacts, onChanged }: TaskContactsSectionProps) {
  return (
    <section className="grid grid-cols-1 gap-3 xl:grid-cols-2">
      <ContactGroup
        taskId={taskId}
        role="owner"
        icon={<UserCheck className="h-4 w-4 text-emerald-300" />}
        items={contacts.filter((c) => c.role === "owner")}
        onChanged={onChanged}
      />
      <ContactGroup
        taskId={taskId}
        role="contact"
        icon={<Users className="h-4 w-4 text-sky-300" />}
        items={contacts.filter((c) => c.role === "contact")}
        onChanged={onChanged}
      />
    </section>
  );
}

function ContactGroup({
  taskId,
  role,
  icon,
  items,
  onChanged,
}: {
  taskId: string;
  role: ContactRole;
  icon: React.ReactNode;
  items: TaskContact[];
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const title = role === "owner" ? t("taskPlan.ownerTitle") : t("taskPlan.contactTitle");
  const emptyText = role === "owner" ? t("taskPlan.ownerEmpty") : t("taskPlan.contactEmpty");
  const [name, setName] = useState("");
  const [remark, setRemark] = useState("");
  const [busy, setBusy] = useState(false);

  const reportError = (err: unknown) =>
    reportInvokeError(err, {
      context: "tasks.contacts",
      notify: true,
      message: t("taskPlan.operationFailed", { err: String(err).replace(/^Error:\s*/, "") }),
    });

  const add = async () => {
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    try {
      await tasksApi.addContact(taskId, role, trimmed, remark.trim() || undefined);
      setName("");
      setRemark("");
      onChanged();
    } catch (err) {
      reportError(err);
    } finally {
      setBusy(false);
    }
  };

  const remove = async (id: string) => {
    if (busy) return;
    setBusy(true);
    try {
      await tasksApi.removeContact(id);
      onChanged();
    } catch (err) {
      reportError(err);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="rounded-card border border-white/10 bg-white/[0.02] p-3.5">
      <div className="mb-2.5 flex items-center gap-2">
        {icon}
        <h3 className="text-body font-semibold text-slate-100">{title}</h3>
        <span className="rounded bg-white/10 px-1.5 text-micro text-slate-300">{items.length}</span>
      </div>

      <div className="space-y-1.5">
        {items.length === 0 ? (
          <div className="py-2 text-tiny text-slate-500">{emptyText}</div>
        ) : (
          items.map((person) => (
            <div data-ctx-row
              key={person.id}
              className="group flex items-center gap-2.5 rounded-ctl border border-white/5 bg-white/[0.03] px-2.5 py-1.5"
            >
              <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-white/10 text-tiny font-semibold text-slate-200">
                {person.name.slice(0, 1)}
              </span>
              <div className="min-w-0 flex-1">
                <div className="truncate text-caption font-medium text-slate-100">{person.name}</div>
                {person.remark && <div className="truncate text-micro text-slate-400">{person.remark}</div>}
              </div>
              <button
                type="button"
                disabled={busy}
                onClick={() => remove(person.id)}
                title={t("taskPlan.removePerson")}
                aria-label={t("taskPlan.removePerson")}
                className="rounded p-1 text-slate-500 hover:bg-rose-500/15 hover:text-rose-300"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          ))
        )}
      </div>

      <div className="mt-2.5 flex items-center gap-1.5">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void add();
            }
          }}
          placeholder={t("taskPlan.namePlaceholder")}
          className="ui-input h-7 min-w-0 flex-1 px-2 text-tiny"
        />
        <input
          value={remark}
          onChange={(e) => setRemark(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void add();
            }
          }}
          placeholder={t("taskPlan.remarkPlaceholder")}
          className="ui-input h-7 min-w-0 flex-1 px-2 text-tiny"
        />
        <button
          type="button"
          disabled={busy || !name.trim()}
          onClick={() => void add()}
          title={t("taskPlan.add")}
          aria-label={t("taskPlan.add")}
          className="ui-btn ui-btn-primary flex h-7 w-7 shrink-0 items-center justify-center disabled:opacity-40"
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
