import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import {
  Check,
  Copy,
  ExternalLink,
  Pin,
  RefreshCw,
  Scissors,
  Trash2,
} from "lucide-react";
import {
  listHistory,
  type ScreenshotHistoryEntry,
} from "../screenshot/api";
import {
  formatHistoryBytes,
  formatHistoryTime,
  historySourceKey,
} from "../screenshot/historyFormat";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

const ACTION_BTN =
  "flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 transition-colors hover:bg-white/10 hover:text-slate-200 disabled:opacity-40";

/** 截图小组件：最近截图历史，支持复制图片、贴图、定位文件与删除。 */
export default function ScreenshotWidget() {
  const { t } = useTranslation();
  const [entries, setEntries] = useState<ScreenshotHistoryEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const refresh = useCallback(() => {
    listHistory()
      .then((list) => {
        setEntries(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.screenshot.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 15000);

  useEffect(() => {
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  const run = (
    id: string,
    command: string,
    args: Record<string, unknown>,
    context: string,
    failKey: string,
  ) => {
    if (busyId) return;
    setBusyId(id);
    invoke(command, args)
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.screenshot.${context}`,
          notify: true,
          message: t(failKey),
        }),
      )
      .finally(() => setBusyId(null));
  };

  const copyEntry = (entry: ScreenshotHistoryEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    invoke("screenshot_history_copy", { id: entry.id, mode: "image" })
      .then(() => {
        setCopiedId(entry.id);
        window.setTimeout(() => setCopiedId((cur) => (cur === entry.id ? null : cur)), 1400);
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.screenshot.copy",
          notify: true,
          message: t("desktop.screenshot.copyFailed"),
        }),
      )
      .finally(() => setBusyId(null));
  };

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-2 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.screenshot.count", { count: entries.length })}
        </span>
        <button
          type="button"
          title={t("desktop.refresh")}
          aria-label={t("desktop.refresh")}
          onClick={refresh}
          className="ml-auto flex h-6 w-6 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
        >
          <RefreshCw className="h-3.5 w-3.5" />
        </button>
      </div>
      <div className="desktop-widget-scroll min-h-0 flex-1 overflow-y-auto pr-0.5">
        {error && entries.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.screenshot.loadFailed")}
          </div>
        ) : loading && entries.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : entries.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <Scissors className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.screenshot.empty")}</div>
            <button
              type="button"
              onClick={() =>
                openModuleSafely(
                  "screenshot",
                  "desktop.screenshot.open",
                  t("desktop.openModuleFailed"),
                )
              }
              className="ui-btn h-7 px-2.5 text-tiny"
            >
              {t("desktop.screenshot.open")}
            </button>
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {entries.map((entry) => (
              <div data-ctx-row
                key={entry.id}
                className="flex items-center gap-1.5 rounded-ctl bg-white/[0.03] px-2 py-1.5"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="text-caption tabular-nums text-slate-200">
                      {entry.width} × {entry.height}
                    </span>
                    <span className="rounded bg-sky-500/10 px-1 text-micro text-sky-300">
                      {t(historySourceKey(entry.source))}
                    </span>
                    <span className="text-micro tabular-nums text-slate-500">
                      {formatHistoryBytes(entry.bytes)}
                    </span>
                  </div>
                  <div className="truncate text-micro text-slate-500">
                    {formatHistoryTime(entry.createdAt)}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={busyId === entry.id}
                  title={t("desktop.screenshot.copy")}
                  aria-label={t("desktop.screenshot.copy")}
                  onClick={() => copyEntry(entry)}
                  className={ACTION_BTN}
                >
                  {copiedId === entry.id ? (
                    <Check className="h-3 w-3 text-emerald-400" />
                  ) : (
                    <Copy className="h-3 w-3" />
                  )}
                </button>
                <button
                  type="button"
                  disabled={busyId === entry.id}
                  title={t("desktop.screenshot.pin")}
                  aria-label={t("desktop.screenshot.pin")}
                  onClick={() =>
                    run(
                      entry.id,
                      "screenshot_history_pin",
                      { id: entry.id },
                      "pin",
                      "desktop.screenshot.pinFailed",
                    )
                  }
                  className={ACTION_BTN}
                >
                  <Pin className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  disabled={busyId === entry.id}
                  title={t("desktop.screenshot.reveal")}
                  aria-label={t("desktop.screenshot.reveal")}
                  onClick={() =>
                    run(
                      entry.id,
                      "screenshot_history_reveal",
                      { id: entry.id },
                      "reveal",
                      "desktop.screenshot.revealFailed",
                    )
                  }
                  className={ACTION_BTN}
                >
                  <ExternalLink className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  disabled={busyId === entry.id}
                  title={t("desktop.screenshot.delete")}
                  aria-label={t("desktop.screenshot.delete")}
                  onClick={() =>
                    run(
                      entry.id,
                      "screenshot_history_delete",
                      { id: entry.id },
                      "delete",
                      "desktop.screenshot.deleteFailed",
                    )
                  }
                  className={`${ACTION_BTN} hover:text-rose-300`}
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
