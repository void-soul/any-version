// IDE 账号页签工具条上的「导入 CLI」按钮：把勾选的账号批量导入 CLI 账号库。
//
// 单独成组件是为了不把 BuddyPanel.tsx 撑大（它已在 ≥500 行白名单边缘）。
// 导入是「同一个人只留一条」：已存在就是覆盖凭据，不会多出重复条目。
import { Download } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { TOOL_BTN } from "./BuddyPanel.model";

interface BuddyCliImportButtonProps {
  /** 当前 IDE 平台 id（codebuddy-cn / workbuddy） */
  platform: string;
  /** 当前勾选的账号 id */
  selectedIds: readonly string[];
  /** 面板整体忙碌中 */
  disabled: boolean;
  onMessage: (ok: boolean, text: string) => void;
}

export function BuddyCliImportButton({
  platform,
  selectedIds,
  disabled,
  onMessage,
}: BuddyCliImportButtonProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);

  const importSelected = async () => {
    if (selectedIds.length === 0) return;
    setBusy(true);
    try {
      const outcome = await invoke<{ total: number; added: number; updated: number }>(
        "buddy_cli_import_accounts",
        { platform, accountIds: [...selectedIds] },
      );
      onMessage(
        true,
        t("buddy.cli.importedSummary", {
          added: outcome.added,
          updated: outcome.updated,
          total: outcome.total,
        }),
      );
    } catch (error) {
      onMessage(false, t("buddy.cli.importFailed", { error: String(error) }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <button
      onClick={() => void importSelected()}
      disabled={disabled || busy || selectedIds.length === 0}
      className={TOOL_BTN}
      title={t("buddy.cli.importFromIde")}
    >
      <Download className="w-3 h-3" /> {t("buddy.cli.importFromIde")}
    </button>
  );
}
