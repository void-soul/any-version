import { useTranslation } from "react-i18next";
import { Trash2 } from "lucide-react";

/**
 * 删除会话确认弹窗（含「数据库快照备份失败」第三态）。
 *
 * 抽成独立组件的原因：`useBuddySessions.tsx` 已接近 AUDIT-049 的 500 行上限，
 * 第三态（备份失败 → 用户显式放行）不能继续堆进去。
 *
 * 第三态语义对齐 WorkDaddy `inject.js:11540-11551`：后端返回 `backupFailed` +
 * `backupFailureToken` 时**不关弹窗**，标题/正文/按钮改成「继续永久删除」，
 * 用户再点一次才带令牌重发。
 */
export function BuddySessionDeleteDialog({
  ids,
  label,
  busy,
  backupFailed,
  onCancel,
  onConfirm,
}: {
  ids: string[];
  label: string;
  busy: boolean;
  backupFailed: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="fixed inset-0 z-[130] modal-mask flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
      <div className="w-[360px] max-w-[95vw] rounded-panel border border-white/10 bg-slate-900/95 shadow-2xl p-5">
        <div className="flex items-center gap-2.5 mb-4">
          <div className="w-9 h-9 rounded-card bg-rose-500/15 border border-rose-500/30 flex items-center justify-center">
            <Trash2 className="w-4 h-4 text-rose-400" />
          </div>
          <div className="flex-1">
            <h3 className="text-sm font-bold text-white">
              {backupFailed
                ? t("buddy.sessions.deleteBackupFailedTitle")
                : t("buddy.sessions.deleteTitle")}
            </h3>
          </div>
          <button
            onClick={onCancel}
            className="p-1.5 rounded-ctl hover:bg-white/10 text-slate-400 cursor-pointer"
          >
            ✕
          </button>
        </div>
        <p className="text-body text-slate-300 leading-relaxed mb-5 break-all">
          {backupFailed
            ? t("buddy.sessions.deleteBackupFailedBody")
            : ids.length === 1
              ? t("buddy.sessions.deleteConfirm", { title: label })
              : t("buddy.sessions.deleteConfirmBatch", { count: ids.length })}
        </p>
        <div className="flex justify-end gap-2">
          <button
            onClick={onCancel}
            className="px-3 py-1.5 rounded-ctl text-caption text-slate-400 hover:bg-white/5 cursor-pointer"
          >
            {t("buddy.cancel")}
          </button>
          <button
            onClick={onConfirm}
            disabled={busy}
            className="px-4 py-1.5 rounded-ctl text-caption bg-rose-600 hover:bg-rose-500 text-white font-semibold cursor-pointer disabled:opacity-50"
          >
            {backupFailed
              ? t("buddy.sessions.deleteBackupFailedContinue")
              : t("buddy.deleteConfirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
