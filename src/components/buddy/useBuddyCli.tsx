// CodeBuddy CLI（cbc）相关的前端交互。
//
// CLI 不是第三个平台账号库：账号仍然来自 CodeBuddy CN 账号库，
// 这里只做「把选中账号写进 cbc 的全局登录态」与「按账号启动 cbc」。
//
// 参考仓 cockpit-tools 的对应实现：
// - `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`（登录态文件格式）
// - `src-tauri/src/commands/codebuddy_cn.rs::inject_codebuddy_cn_to_cli`（注入编排）

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { reportInvokeError } from "../../utils/invokeOrReport";

export interface CliInjectOutcome {
  authFile: string;
  accountLabel: string;
  cliInstalled: boolean;
}

/** CodeBuddy CLI（cbc）面板状态与动作。 */
export function useBuddyCli(onMessage: (ok: boolean, text: string) => void) {
  const { t } = useTranslation();
  const [cliBusy, setCliBusy] = useState(false);
  const [cliInstalled, setCliInstalled] = useState<boolean | null>(null);

  /** 检测本机是否安装了 CodeBuddy CLI（只查一次，失败不阻塞面板）。 */
  const refreshCliAvailability = useCallback(async () => {
    try {
      const available = await invoke<boolean>("buddy_cli_available");
      setCliInstalled(available);
      return available;
    } catch (error) {
      reportInvokeError(error, { context: "检测 CodeBuddy CLI" });
      setCliInstalled(null);
      return false;
    }
  }, []);

  /** 把账号登录态写入 cbc 的全局登录态文件。 */
  const injectToCli = useCallback(
    async (accountId: string) => {
      setCliBusy(true);
      try {
        const outcome = await invoke<CliInjectOutcome>("buddy_inject_account_to_cli", {
          accountId,
        });
        setCliInstalled(outcome.cliInstalled);
        // 注入后必须提示重启：正在运行的 cbc 刷新 token 时会把原账号写回。
        onMessage(
          true,
          `${t("buddy.cli.injected", { account: outcome.accountLabel })} ${t("buddy.cli.restartHint")}`,
        );
      } catch (error) {
        onMessage(false, t("buddy.cli.injectFailed", { error: String(error) }));
      } finally {
        setCliBusy(false);
      }
    },
    [onMessage, t],
  );

  /** 按账号启动 cbc（独立 config 目录，可与全局登录态并存）。 */
  const launchCli = useCallback(
    async (accountId: string) => {
      setCliBusy(true);
      try {
        const text = await invoke<string>("buddy_launch_cli", {
          accountId,
          workingDir: null,
        });
        onMessage(true, text);
      } catch (error) {
        onMessage(false, t("buddy.cli.launchFailed", { error: String(error) }));
      } finally {
        setCliBusy(false);
      }
    },
    [onMessage, t],
  );

  return { cliBusy, cliInstalled, refreshCliAvailability, injectToCli, launchCli };
}
