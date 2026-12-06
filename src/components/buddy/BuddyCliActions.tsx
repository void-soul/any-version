// CodeBuddy CLI 在账号行操作列里的按钮组。
//
// 单独成组件是为了不把 BuddyPanel.tsx 撑大（它已在 ≥500 行白名单边缘），
// 同时把 CLI 的状态（是否安装、忙碌态）收在组件内部，面板只管渲染。
//
// 语义要点（对齐参考仓 cockpit-tools `codebuddy_inject.rs`）：
// - 注入写的是 cbc 的**全局**登录态文件（本机所有 cbc 进程共用），不是「以某账号启动」；
// - 桌面端切号写的是 `state.vscdb` secret，两处独立存储，互不影响；
// - 正在运行的 cbc 持有内存态，刷新 token 时会把旧账号写回 → 注入后必须退出重启。
import { Play, Terminal } from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { ACC_BTN } from "./BuddyPanel.model";
import { useBuddyCli } from "./useBuddyCli";

interface BuddyCliActionsProps {
  /** 目标账号 id */
  accountId: string;
  /** 当前平台；只有 codebuddy-cn 有 CLI */
  platform: string;
  /** 面板整体忙碌中 */
  busy: boolean;
  /** 消息提示回调 */
  onMessage: (ok: boolean, text: string) => void;
}

export function BuddyCliActions({
  accountId,
  platform,
  busy,
  onMessage,
}: BuddyCliActionsProps) {
  const { t } = useTranslation();
  const { cliBusy, cliInstalled, refreshCliAvailability, injectToCli, launchCli } =
    useBuddyCli(onMessage);

  // 本机是否安装 cbc：决定「启动」按钮是否可用。
  // 探测失败不阻塞面板 —— 注入登录态不需要 cbc 已安装。
  useEffect(() => {
    if (platform !== "codebuddy-cn") return;
    void refreshCliAvailability();
  }, [platform, refreshCliAvailability]);

  if (platform !== "codebuddy-cn") return null;

  return (
    <>
      <button
        onClick={() => void injectToCli(accountId)}
        disabled={busy || cliBusy}
        className={ACC_BTN}
        title={t("buddy.cli.inject")}
      >
        <Terminal className="w-3 h-3" />
      </button>
      <button
        onClick={() => void launchCli(accountId)}
        disabled={busy || cliBusy || cliInstalled === false}
        className={ACC_BTN}
        title={
          cliInstalled === false
            ? t("buddy.cli.notInstalled")
            : t("buddy.cli.launch")
        }
      >
        <Play className="w-3 h-3" />
      </button>
    </>
  );
}
