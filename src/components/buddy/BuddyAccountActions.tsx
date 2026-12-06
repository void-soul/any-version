// 账号行最右侧的操作列：切换当前账号 + CodeBuddy CLI（cbc）登录态注入/启动。
//
// 单独成组件是为了不把 BuddyPanel.tsx 撑大（它已在 ≥500 行白名单边缘），
// 同时让「切换账号」和 cbc 两个按钮共用同一个动作列容器。
import { LogIn } from "lucide-react";
import { ACC_BTN, COL_ACTIONS } from "./BuddyPanel.model";
import { BuddyCliActions } from "./BuddyCliActions";

interface BuddyAccountActionsProps {
  /** 目标账号 id */
  accountId: string;
  /** 当前平台；只有 codebuddy-cn 有 CLI */
  platform: string;
  /** 面板整体忙碌中 */
  busy: boolean;
  /** 是否为当前账号（切换按钮禁用） */
  isCurrent: boolean;
  /** 切换按钮的悬停提示（跨域账号给详细原因） */
  switchTitle?: string;
  /** 切换当前账号 */
  onSwitch: (accountId: string) => void;
  /** 消息提示回调 */
  onMessage: (ok: boolean, text: string) => void;
}

export function BuddyAccountActions({
  accountId,
  platform,
  busy,
  isCurrent,
  switchTitle,
  onSwitch,
  onMessage,
}: BuddyAccountActionsProps) {
  return (
    <div style={{ width: COL_ACTIONS }} className="flex items-center justify-end gap-1 px-1 flex-shrink-0 border-l border-white/5">
      <button
        onClick={() => onSwitch(accountId)}
        disabled={busy || isCurrent}
        className={ACC_BTN}
        title={switchTitle}
      >
        <LogIn className="w-3 h-3" />
      </button>
      <BuddyCliActions accountId={accountId} platform={platform} busy={busy} onMessage={onMessage} />
    </div>
  );
}
