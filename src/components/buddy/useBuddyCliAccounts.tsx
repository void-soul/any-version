// CodeBuddy CLI（cbc）账号库的前端交互。
//
// CLI 账号与 IDE 账号**分开**：这里管理的是 CLI 侧自己的账号库
// （后端 `<数据目录>/buddy/codebuddy_cli/`），IDE 账号只是「可能的来源之一」。
//
// 参考仓 cockpit-tools 的对应实现：
// - `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`（登录态文件格式）
// - `src-tauri/src/commands/codebuddy_cn.rs::inject_codebuddy_cn_to_cli`（注入编排）

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { reportInvokeError } from "../../utils/invokeOrReport";

export interface CliAccountItem {
  id: string;
  label: string;
  email: string;
  uid: string | null;
  remark: string | null;
  /** 来源：local（本机 cbc 导入）/ ide（从 CodeBuddy CN 复制）/ token（手动粘贴） */
  source: string;
  expiresAt: number | null;
  domain: string | null;
  /** 是否是 cbc 当前登录的账号 */
  isCurrent: boolean;
  createdAt: number;
  lastUsed: number;
}

interface CliLibraryView {
  accounts: CliAccountItem[];
  workingDir: string | null;
  currentUid: string | null;
}

/** CLI 账号的来源：手动粘贴 token。 */
export const CLI_SOURCE_TOKEN = "token";
/** CLI 账号的来源：从 CodeBuddy CN 账号复制。 */
export const CLI_SOURCE_IDE = "ide";
/** CLI 账号的来源：从本机 cbc 登录态导入。 */
export const CLI_SOURCE_LOCAL = "local";

export function useBuddyCliAccounts(onMessage: (ok: boolean, text: string) => void) {
  const { t } = useTranslation();
  const [accounts, setAccounts] = useState<CliAccountItem[]>([]);
  const [workingDir, setWorkingDir] = useState<string | null>(null);
  const [cliInstalled, setCliInstalled] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);

  /** 读取账号库 + 工作目录，并顺手探测本机是否装了 cbc。 */
  const refresh = useCallback(async () => {
    try {
      const view = await invoke<CliLibraryView>("buddy_cli_list_accounts");
      setAccounts(view.accounts);
      setWorkingDir(view.workingDir);
      const installed = await invoke<boolean>("buddy_cli_available");
      setCliInstalled(installed);
      return view;
    } catch (error) {
      reportInvokeError(error, { context: "读取 CodeBuddy CLI 账号库" });
      return null;
    }
  }, []);

  /** 新增账号：source 决定走本机导入 / IDE 复制 / 手动 token。 */
  const addAccount = useCallback(
    async (options: {
      source: string;
      ideAccountId?: string;
      accessToken?: string;
      refreshToken?: string;
      label?: string;
    }) => {
      setBusy(true);
      try {
        await invoke("buddy_cli_add_account", {
          source: options.source,
          ideAccountId: options.ideAccountId ?? null,
          accessToken: options.accessToken ?? null,
          refreshToken: options.refreshToken ?? null,
          label: options.label ?? null,
        });
        await refresh();
        onMessage(true, t("buddy.cli.added"));
      } catch (error) {
        onMessage(false, t("buddy.cli.addFailed", { error: String(error) }));
      } finally {
        setBusy(false);
      }
    },
    [onMessage, refresh, t],
  );

  /** 改备注（传空串清除）。 */
  const updateRemark = useCallback(
    async (accountId: string, remark: string) => {
      try {
        await invoke("buddy_cli_update_account", { accountId, remark });
        await refresh();
      } catch (error) {
        onMessage(false, t("buddy.cli.updateFailed", { error: String(error) }));
      }
    },
    [onMessage, refresh, t],
  );

  /** 删除账号。 */
  const removeAccount = useCallback(
    async (accountId: string) => {
      try {
        await invoke("buddy_cli_delete_account", { accountId });
        await refresh();
        onMessage(true, t("buddy.cli.deleted"));
      } catch (error) {
        onMessage(false, t("buddy.cli.deleteFailed", { error: String(error) }));
      }
    },
    [onMessage, refresh, t],
  );

  /** 批量删除账号（勾选后一次性删）。 */
  const removeAccounts = useCallback(
    async (accountIds: string[]) => {
      if (accountIds.length === 0) return;
      setBusy(true);
      try {
        const deleted = await invoke<number>("buddy_cli_delete_accounts", { accountIds });
        await refresh();
        onMessage(true, t("buddy.cli.deletedSelected", { count: deleted }));
      } catch (error) {
        onMessage(false, t("buddy.cli.deleteFailed", { error: String(error) }));
      } finally {
        setBusy(false);
      }
    },
    [onMessage, refresh, t],
  );

  /** 切换到某个 CLI 账号：写登录态 + 接管会话目录 + 收敛会话归属。 */
  const switchAccount = useCallback(
    async (accountId: string) => {
      setBusy(true);
      try {
        const outcome = await invoke<{
          accountLabel: string;
          syncedConversations: number;
          currentUid: string | null;
        }>("buddy_cli_switch_account", { accountId });
        await refresh();
        onMessage(
          true,
          `${t("buddy.cli.switched", { account: outcome.accountLabel })} ${t(
            "buddy.cli.syncedConversations",
            { count: outcome.syncedConversations },
          )} ${t("buddy.cli.restartHint")}`,
        );
      } catch (error) {
        onMessage(false, t("buddy.cli.switchFailed", { error: String(error) }));
      } finally {
        setBusy(false);
      }
    },
    [onMessage, refresh, t],
  );

  /** 按账号启动 cbc（会话目录走受管 home，打开就是最新会话）。 */
  const launch = useCallback(
    async (accountId: string) => {
      setBusy(true);
      try {
        const text = await invoke<string>("buddy_cli_launch", { accountId });
        await refresh();
        onMessage(true, text);
      } catch (error) {
        onMessage(false, t("buddy.cli.launchFailed", { error: String(error) }));
      } finally {
        setBusy(false);
      }
    },
    [onMessage, refresh, t],
  );

  /** 设置启动工作目录（传 null 恢复默认：用户主目录）。 */
  const saveWorkingDir = useCallback(
    async (dir: string | null) => {
      try {
        const saved = await invoke<string | null>("buddy_cli_set_working_dir", { dir });
        setWorkingDir(saved);
      } catch (error) {
        onMessage(false, t("buddy.cli.workingDirFailed", { error: String(error) }));
      }
    },
    [onMessage, t],
  );

  return {
    accounts,
    workingDir,
    cliInstalled,
    busy,
    refresh,
    addAccount,
    updateRemark,
    removeAccount,
    removeAccounts,
    switchAccount,
    launch,
    saveWorkingDir,
  };
}
