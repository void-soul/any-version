// CodeBuddy CLI（cbc）账号面板。
//
// CLI 账号与 IDE 账号分开：这里是 CLI 侧自己的账号库，注入与启动都以它为准。
// 账号三个来源：本机 cbc 登录态导入 / 从 CodeBuddy CN 账号复制 / 手动粘贴 token。
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, Pencil, Play, Plus, Terminal, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { SharedModal } from "../shared/Modal";
import { SharedButton, inputCls, labelCls } from "../shared/Button";
import { ACC_BTN } from "./BuddyPanel.model";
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

function formatExpiry(value: number | null, t: (key: string, options?: Record<string, unknown>) => string) {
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
            <div key={account.id} className="flex items-center gap-2 px-3 py-2 text-tiny">
              <span className="font-semibold text-white truncate max-w-[220px]">
                {account.remark || account.label || account.id}
              </span>
              <span className="text-slate-500">{t(`buddy.cli.source.${account.source}`)}</span>
              <span className="text-slate-500 truncate max-w-[260px]">
                {formatExpiry(account.expiresAt, t)}
              </span>
              <span className="ml-auto flex items-center gap-1">
                <button
                  type="button"
                  className={ACC_BTN}
                  title={t("buddy.cli.inject")}
                  disabled={cli.busy}
                  onClick={() => void cli.inject(account.id)}
                >
                  <Terminal className="w-3 h-3" />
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
                  onClick={() => void cli.removeAccount(account.id)}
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
    </div>
  );
}
