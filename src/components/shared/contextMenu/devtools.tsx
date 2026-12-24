import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Code2 } from "lucide-react";
import i18n from "../../../i18n/index";
import { reportInvokeError } from "../../../utils/invokeOrReport";

/** 打开当前窗口的开发者工具（开发、正式版均可用）。 */
export function openDevtools() {
  invoke("app_open_devtools").catch((err) =>
    reportInvokeError(err, {
      context: "contextMenu.devtools",
      notify: true,
      message: i18n.t("contextMenu.devtoolsFailed"),
    }),
  );
}

/** 供模块自有右键菜单追加的「开发者工具」条目；`className` 沿用该菜单自己的条目样式。 */
export function DevtoolsMenuItem({ className, onDone }: { className: string; onDone: () => void }) {
  const { t } = useTranslation();
  return (
    <>
      <div className="my-1 border-t border-white/10" />
      <button
        type="button"
        className={className}
        onClick={() => {
          onDone();
          openDevtools();
        }}
      >
        <Code2 className="h-3.5 w-3.5 shrink-0" />
        {t("contextMenu.devtools")}
      </button>
    </>
  );
}
