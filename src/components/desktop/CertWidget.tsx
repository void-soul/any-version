import { useCallback, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { RefreshCw, ShieldCheck } from "lucide-react";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { openModuleSafely } from "./widgetUtils";

interface Certificate {
  id: string;
  domains: string[];
  status: string;
  not_after?: string | null;
  last_error?: string | null;
}

function daysUntil(iso: string | null | undefined): number | null {
  if (!iso) return null;
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return null;
  return Math.ceil((ts - Date.now()) / 86_400_000);
}

const EXPIRING_SOON_DAYS = 30;

/** 证书小组件：按到期时间排序展示托管证书，高亮临期与过期项。 */
export default function CertWidget() {
  const { t } = useTranslation();
  const [certs, setCerts] = useState<Certificate[]>([]);
  const [onlyExpiring, setOnlyExpiring] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const refresh = useCallback(() => {
    invoke<Certificate[]>("cert_list")
      .then((list) => {
        setCerts(list);
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.cert.load");
      })
      .finally(() => setLoading(false));
  }, []);

  useVisibleInterval(refresh, 60000);

  const rows = useMemo(() => {
    const mapped = certs.map((cert) => ({ cert, daysLeft: daysUntil(cert.not_after) }));
    mapped.sort((a, b) => {
      if (a.daysLeft === null && b.daysLeft === null) return 0;
      if (a.daysLeft === null) return 1;
      if (b.daysLeft === null) return -1;
      return a.daysLeft - b.daysLeft;
    });
    return onlyExpiring
      ? mapped.filter((row) => row.daysLeft !== null && row.daysLeft <= EXPIRING_SOON_DAYS)
      : mapped;
  }, [certs, onlyExpiring]);

  const openCert = () =>
    openModuleSafely("cert", "desktop.cert.open", t("desktop.openModuleFailed"));

  return (
    <div className="flex h-full min-h-0 flex-col px-2.5 pb-2">
      <div className="flex shrink-0 items-center gap-1.5 py-1.5">
        <span className="text-tiny text-slate-400">
          {t("desktop.cert.count", { count: certs.length })}
        </span>
        <button
          type="button"
          aria-pressed={onlyExpiring}
          onClick={() => setOnlyExpiring((v) => !v)}
          className={`rounded-ctl px-1.5 h-6 text-tiny transition-colors ${
            onlyExpiring
              ? "bg-amber-500/20 text-amber-300"
              : "bg-white/5 text-slate-400 hover:bg-white/10 hover:text-slate-200"
          }`}
        >
          {t("desktop.cert.onlyExpiring")}
        </button>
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
        {error && certs.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-400">
            {t("desktop.cert.loadFailed")}
          </div>
        ) : loading && certs.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.loading")}
          </div>
        ) : certs.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
            <ShieldCheck className="h-6 w-6 text-slate-600" />
            <div className="text-caption text-slate-500">{t("desktop.cert.empty")}</div>
            <button type="button" onClick={openCert} className="ui-btn h-7 px-2.5 text-tiny">
              {t("desktop.cert.open")}
            </button>
          </div>
        ) : rows.length === 0 ? (
          <div className="flex h-full items-center justify-center text-caption text-slate-500">
            {t("desktop.cert.noExpiring")}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5">
            {rows.map(({ cert, daysLeft }) => {
              const mainDomain = cert.domains[0] || cert.id;
              const extra = cert.domains.length - 1;
              const tone =
                daysLeft === null
                  ? "text-slate-500"
                  : daysLeft < 0
                    ? "text-rose-300"
                    : daysLeft <= 7
                      ? "text-rose-300"
                      : daysLeft <= EXPIRING_SOON_DAYS
                        ? "text-amber-300"
                        : "text-emerald-300";
              const badge =
                daysLeft === null
                  ? "–"
                  : daysLeft < 0
                    ? t("desktop.cert.expired")
                    : daysLeft === 0
                      ? t("desktop.cert.expiresToday")
                      : t("desktop.cert.daysLeft", { days: daysLeft });
              return (
                <button
                  key={cert.id}
                  type="button"
                  onClick={openCert}
                  title={cert.last_error || mainDomain}
                  className="flex w-full items-center gap-2 rounded-ctl px-1.5 py-1 text-left transition-colors hover:bg-white/5"
                >
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-caption text-slate-200">
                      {mainDomain}
                      {extra > 0 ? ` +${extra}` : ""}
                    </span>
                    <span className="block truncate text-micro text-slate-500">
                      {cert.last_error || cert.status}
                    </span>
                  </span>
                  <span className={`shrink-0 rounded bg-white/5 px-1.5 text-micro ${tone}`}>
                    {badge}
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
