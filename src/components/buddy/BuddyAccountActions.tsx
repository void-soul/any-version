// 账号行最右侧的操作列：切换当前账号。
//
// 单独成组件是为了不把 BuddyPanel.tsx 撑大（它已在 ≥500 行白名单边缘）。
// CodeBuddy CLI 的动作不在这里：CLI 有自己的账号库与面板，与 IDE 账号分开。
import { LogIn } from "lucide-react";
import { ACC_BTN, COL_ACTIONS } from "./BuddyPanel.model";

interface BuddyAccountActionsProps {
  /** 目标账号 id */
  accountId: string;
  /** 面板整体忙碌中 */
  busy: boolean;
  /** 是否为当前账号（切换按钮禁用） */
  isCurrent: boolean;
  /** 切换按钮的悬停提示（跨域账号给详细原因） */
  switchTitle?: string;
  /** 切换当前账号 */
  onSwitch: (accountId: string) => void;
}

export function BuddyAccountActions({
  accountId,
  busy,
  isCurrent,
  switchTitle,
  onSwitch,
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
    </div>
  );
}
