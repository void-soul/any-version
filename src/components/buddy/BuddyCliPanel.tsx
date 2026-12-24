// CodeBuddy CLI（cbc）账号面板。
//
// CLI 账号与 IDE 账号分开：这里是 CLI 侧自己的账号库，切换与启动都以它为准。
// 账号三个来源：本机 cbc 登录态导入 / 从 CodeBuddy CN 账号复制 / 手动粘贴 token。
//
// 勾选、全选、批量删除与两个 IDE 页签同构（共用 accountSelection），
// 行内「切换」= 把该账号切成 cbc 当前登录账号（写登录态 + 接管会话目录）。
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { CheckCheck, FolderOpen, LogIn, Pencil, Play, Plus, Terminal, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { SharedModal } from "../shared/Modal";
import { SharedButton, inputCls, labelCls } from "../shared/Button";
import { ACC_BTN, TOOL_BTN, TOOL_BTN_DANGER } from "./BuddyPanel.model";
import { isAllSelected, toggleSelectAll, toggleSelection } from "./accountSelection";
import {
  CLI_SOURCE_IDE,
  CLI_SOURCE_LOCAL,
  CLI_SOURCE_TOKEN,
  useBuddyCliAccounts,
  type CliAccountItem,
} from "./useBuddyCliAccounts";

/** CodeBuddy CN 账号（用于「复制到 CLI」时的选择列表）。 */
interface IdeAccountItem {
  id: string;
  email: string;
  nickname?: string | null;
  remark?: string | null;
}

function formatExpiry(value: number | null, t: TFunction) {
  if (!value || value <= 0) return t("buddy.cli.noExpiry");
  return new Date(value).toLocaleString();
}

export function BuddyCliPanel({ onMessage }: { onMessage: (ok: boolean, text: string) => void }) {
  const { t } = useTranslation();
  const cli = useBuddyCliAccounts(onMessage);
  const [ideAccounts, setIdeAccounts] = useState<IdeAccountItem[]>([]);
  const [ideOpen, setIdeOpen] = useState(false);
  const [tokenOpen, setTokenOpen] = useState(false);
  const [accessToken, setAccessToken] = useState("");
  const [refreshToken, setRefreshToken] = useState("");
  const [label, setLabel] = useState("");
  const [editing, setEditing] = useState<CliAccountItem | null>(null);
  const [remarkDraft, setRemarkDraft] = useState("");
  // 勾选状态：与两个 IDE 页签同构（全选 / 批量删除都只看这个集合）
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  // 待删除的账号 id（行内删除与批量删除共用一个确认弹窗）
  const [deleteIds, setDeleteIds] = useState<string[] | null>(null);

  const allIds = cli.accounts.map((account) => account.id);
  const allSelected = isAllSelected(selectedIds, allIds);
  const selectedCount = selectedIds.size;

  useEffect(() => {
    void cli.refresh();
  }, [cli.refresh]);

  /** 打开「从 CodeBuddy CN 复制」的选择列表。 */
  const openIdePicker = async () => {
    try {
      const accounts = await invoke<IdeAccountItem[]>("buddy_list_accounts", {
        platform: "codebuddy-cn",
      });
      setIdeAccounts(accounts);
      setIdeOpen(true);
    } catch (error) {
      onMessage(false, t("buddy.cli.ideListFailed", { error: String(error) }));
    }
  };

  const copyFromIde = async (accountId: string) => {
    setIdeOpen(false);
    await cli.addAccount({ source: CLI_SOURCE_IDE, ideAccountId: accountId });
  };

  const submitToken = async () => {
    if (!accessToken.trim()) return;
    setTokenOpen(false);
    const payload = {
      source: CLI_SOURCE_TOKEN,
      accessToken: accessToken.trim(),
      refreshToken: refreshToken.trim(),
      label: label.trim(),
    };
    setAccessToken("");
    setRefreshToken("");
    setLabel("");
    await cli.addAccount(payload);
  };

  const saveRemark = async () => {
    if (!editing) return;
    const target = editing;
    setEditing(null);
    await cli.updateRemark(target.id, remarkDraft.trim());
  };

  const pickWorkingDir = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") await cli.saveWorkingDir(picked);
  };

  return (
    <div className="flex-1 overflow-y-auto px-4 py-3 space-y-3">
      {/* 工具条：工作目录 + 三个添加入口 */}
      <div className="flex flex-wrap items-center gap-2 text-tiny">
        <span className="text-slate-500">{t("buddy.cli.workingDir")}</span>
        <span className="text-slate-300 break-all">
          {cli.workingDir || t("buddy.cli.workingDirDefault")}
        </span>
        <button type="button" className="ui-btn px-2 py-1" onClick={() => void pickWorkingDir()}>
          <FolderOpen className="w-3 h-3" />
          {t("buddy.cli.chooseWorkingDir")}
        </button>
        {cli.workingDir && (
          <button
            type="button"
            className="ui-btn px-2 py-1"
            onClick={() => void cli.saveWorkingDir(null)}
          >
            {t("buddy.cli.clearWorkingDir")}
          </button>
        )}
        <span className="ml-auto flex flex-wrap items-center gap-2">
          {/* 勾选批量操作：与 IDE 页签同一套语义（全选按当前列表取反） */}
          <button
            type="button"
            className={TOOL_BTN}
            disabled={allIds.length === 0}
            onClick={() => setSelectedIds((previous) => toggleSelectAll(previous, allIds))}
            title={t("buddy.selectAll")}
          >
            <CheckCheck className="w-3 h-3" />
            {allSelected ? t("buddy.selectAllClear") : t("buddy.selectAll")}
          </button>
          <button
            type="button"
            className={TOOL_BTN_DANGER}
            disabled={selectedCount === 0}
            onClick={() => setDeleteIds([...selectedIds])}
            title={t("buddy.delete")}
          >
            <Trash2 className="w-3 h-3" /> {t("buddy.cli.deleteSelected", { count: selectedCount })}
          </button>
          <button
            type="button"
            className="ui-btn px-2 py-1"
            disabled={cli.busy}
            onClick={() => void cli.addAccount({ source: CLI_SOURCE_LOCAL })}
          >
            <Terminal className="w-3 h-3" />
            {t("buddy.cli.addFromLocal")}
          </button>
          <button
            type="button"
            className="ui-btn px-2 py-1"
            disabled={cli.busy}
            onClick={() => void openIdePicker()}
          >
            {t("buddy.cli.addFromIde")}
          </button>
          <button
            type="button"
            className="ui-btn px-2 py-1"
            disabled={cli.busy}
            onClick={() => setTokenOpen(true)}
          >
            <Plus className="w-3 h-3" />
            {t("buddy.cli.addByToken")}
          </button>
        </span>
      </div>

      {cli.cliInstalled === false && (
        <p className="text-tiny text-amber-300/90">{t("buddy.cli.notInstalled")}</p>
      )}
      <p className="text-tiny text-slate-500">{t("buddy.cli.restartHint")}</p>

      {/* 账号列表 */}
      {cli.accounts.length === 0 ? (
        <p className="text-tiny text-slate-500 py-4">{t("buddy.cli.empty")}</p>
      ) : (
        <div className="rounded-ctl border border-white/10 divide-y divide-white/5">
          {cli.accounts.map((account) => (
            <div data-ctx-row
              key={account.id}
              className={`flex items-center gap-2 px-3 py-2 text-tiny ${
                account.isCurrent
                  ? "bg-emerald-500/[0.06] ring-1 ring-inset ring-emerald-400/50"
                  : selectedIds.has(account.id)
                    ? "bg-[var(--module-accent-soft)]"
                    : ""
              }`}
            >
              <input
                type="checkbox"
                checked={selectedIds.has(account.id)}
                onChange={() =>
                  setSelectedIds((previous) => toggleSelection(previous, account.id))
                }
                className="accent-[var(--module-accent)] w-3 h-3 flex-shrink-0 cursor-pointer"
              />
              <span className="font-semibold text-white truncate max-w-[220px]">
                {account.remark || account.label || account.id}
              </span>
              {account.isCurrent && (
                <span className="text-emerald-300 flex-shrink-0">{t("buddy.cli.current")}</span>
              )}
              <span className="text-slate-500">{t(`buddy.cli.source.${account.source}`)}</span>
              <span className="text-slate-500 truncate max-w-[260px]">
                {formatExpiry(account.expiresAt, t)}
              </span>
              <span className="ml-auto flex items-center gap-1">
                <button
                  type="button"
                  className={ACC_BTN}
                  title={t("buddy.cli.switch")}
                  disabled={cli.busy || account.isCurrent}
                  onClick={() => void cli.switchAccount(account.id)}
                >
                  <LogIn className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  className={ACC_BTN}
                  title={cli.cliInstalled === false ? t("buddy.cli.notInstalled") : t("buddy.cli.launch")}
                  disabled={cli.busy || cli.cliInstalled === false}
                  onClick={() => void cli.launch(account.id)}
                >
                  <Play className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  className={ACC_BTN}
                  title={t("buddy.cli.rename")}
                  onClick={() => {
                    setEditing(account);
                    setRemarkDraft(account.remark ?? "");
                  }}
                >
                  <Pencil className="w-3 h-3" />
                </button>
                <button
                  type="button"
                  className={ACC_BTN}
                  title={t("buddy.cli.remove")}
                  onClick={() => setDeleteIds([account.id])}
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </span>
            </div>
          ))}
        </div>
      )}

      {/* 从 CodeBuddy CN 账号复制 */}
      <SharedModal open={ideOpen} onClose={() => setIdeOpen(false)} title={t("buddy.cli.idePickerTitle")} width={520}>
        <div className="space-y-1 max-h-[50vh] overflow-y-auto">
          {ideAccounts.length === 0 && <p className="text-tiny text-slate-500">{t("buddy.cli.empty")}</p>}
          {ideAccounts.map((account) => (
            <button
              key={account.id}
              type="button"
              className="w-full text-left ui-btn px-2 py-1.5 text-tiny"
              onClick={() => void copyFromIde(account.id)}
            >
              {account.remark || account.nickname || account.email || account.id}
            </button>
          ))}
        </div>
      </SharedModal>

      {/* 手动粘贴 token */}
      <SharedModal open={tokenOpen} onClose={() => setTokenOpen(false)} title={t("buddy.cli.tokenDialogTitle")} width={520}>
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault();
            void submitToken();
          }}
        >
          <label className={labelCls}>
            {t("buddy.cli.tokenLabel")}
            <input
              autoFocus
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder={t("buddy.cli.tokenLabelPlaceholder")}
              className={`${inputCls} mt-1`}
            />
          </label>
          <label className={labelCls}>
            {t("buddy.cli.accessToken")}
            <textarea
              value={accessToken}
              onChange={(event) => setAccessToken(event.target.value)}
              rows={3}
              className={`${inputCls} mt-1`}
            />
          </label>
          <label className={labelCls}>
            {t("buddy.cli.refreshToken")}
            <textarea
              value={refreshToken}
              onChange={(event) => setRefreshToken(event.target.value)}
              rows={3}
              className={`${inputCls} mt-1`}
            />
          </label>
          <div className="flex justify-end gap-2">
            <SharedButton type="button" onClick={() => setTokenOpen(false)}>
              {t("common.cancel")}
            </SharedButton>
            <SharedButton variant="primary" type="submit" disabled={!accessToken.trim()}>
              {t("common.save")}
            </SharedButton>
          </div>
        </form>
      </SharedModal>

      {/* 改名 */}
      <SharedModal
        open={editing !== null}
        onClose={() => setEditing(null)}
        title={t("buddy.cli.rename")}
        width={420}
      >
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault();
            void saveRemark();
          }}
        >
          <label className={labelCls}>
            {t("buddy.cli.remark")}
            <input
              autoFocus
              value={remarkDraft}
              onChange={(event) => setRemarkDraft(event.target.value)}
              placeholder={t("buddy.cli.remarkPlaceholder")}
              className={`${inputCls} mt-1`}
            />
          </label>
          <div className="flex justify-end gap-2">
            <SharedButton type="button" onClick={() => setEditing(null)}>
              {t("common.cancel")}
            </SharedButton>
            <SharedButton variant="primary" type="submit">
              {t("common.save")}
            </SharedButton>
          </div>
        </form>
      </SharedModal>
      {/* 删除确认（行内删除与批量删除共用一个弹窗） */}
      <SharedModal
        open={deleteIds !== null}
        onClose={() => setDeleteIds(null)}
        title={t("buddy.delTitle")}
        width={420}
      >
        <p className="text-tiny text-slate-300 mb-4">
          {t("buddy.cli.deleteConfirmNames", {
            names: (deleteIds ?? [])
              .map((id) => cli.accounts.find((account) => account.id === id))
              .filter((account): account is CliAccountItem => !!account)
              .map((account) => account.remark || account.label || account.id)
              .join("、"),
          })}
        </p>
        <div className="flex justify-end gap-2">
          <SharedButton type="button" onClick={() => setDeleteIds(null)}>
            {t("common.cancel")}
          </SharedButton>
          <SharedButton
            variant="danger"
            type="button"
            disabled={cli.busy}
            onClick={() => {
              const ids = deleteIds ?? [];
              setDeleteIds(null);
              setSelectedIds(new Set());
              // 单个走单删、多个走批删：两条后端命令都留着用，语义也一样。
              if (ids.length === 1) void cli.removeAccount(ids[0]);
              else void cli.removeAccounts(ids);
            }}
          >
            {t("buddy.deleteConfirm")}
          </SharedButton>
        </div>
      </SharedModal>
    </div>
  );
}
