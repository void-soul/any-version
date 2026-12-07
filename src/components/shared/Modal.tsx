// 共享弹框组件：统一所有模块的模态弹窗样式与交互。
// - 遵循全 app 统一规则：禁止 Esc / 点击遮罩关闭，只能点关闭按钮（见 main.tsx）
// - 主题色使用 --module-accent 系列 CSS 变量，随模块动态主题色联动
// - 用 createPortal 挂到 body，避免被父容器 overflow/transform 裁剪
import { useEffect, useId } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";

import { X } from "lucide-react";

interface SharedModalProps {
  open: boolean;
  onClose: () => void;
  /** Prevent closing while a required save/delete operation is pending. */
  closeDisabled?: boolean;
  title?: React.ReactNode;
  /** 尺寸预设，覆盖最大宽度（px） */
  width?: number;
  /** 自定义 class，追加到面板（如 max-w、overflow） */
  className?: string;
  /** 底部操作区 */
  footer?: React.ReactNode;
  /** 顶栏标题右侧、关闭按钮左侧的附加控件区（如切换下拉框） */
  headerActions?: React.ReactNode;
  /** 内容区是否允许溢出隐藏（适合图片/表格预览） */
  bodyClass?: string;
  children?: React.ReactNode;
}

/**
 * 通用共享弹框。约定：
 * - 只通过 onClose（右上角关闭按钮 / footer 里的取消）关闭；点击遮罩、Esc 均不关闭。
 * - 背景遮罩用 .modal-mask，使 main.tsx 的「弹框打开时全局快捷键不响应」逻辑生效。
 */
export function SharedModal({
  open,
  onClose,
  closeDisabled = false,
  title,
  width = 520,
  className = "",
  footer,
  headerActions,
  bodyClass = "",
  children,
}: SharedModalProps) {
  const { t } = useTranslation();
  const titleId = useId();
  // 弹框打开期间禁止 Esc 关闭（全 app 规则）
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open]);

  if (!open) return null;

  return createPortal(
    // 遮罩与面板外观走通用层 ui-mask / ui-modal（底色取皮肤 token、圆角取 --radius-panel）；
    // 保留 modal-mask 标记，让 main.tsx 的「弹框打开时屏蔽全局快捷键」继续生效。
    <div className="ui-mask modal-mask z-[300] p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={title ? titleId : undefined}
        className={`ui-modal relative flex w-full flex-col shadow-2xl shadow-black/60 ${className}`}
        style={{ maxWidth: width, maxHeight: "88vh" }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* 顶栏：标题 + 关闭按钮（主题色装饰线） */}
        <div className="flex shrink-0 items-center justify-between px-4 py-3 border-b border-white/10 rounded-t-panel">
          <h3 id={titleId} className="text-title font-bold text-white flex items-center gap-2 min-w-0">
            <span className="w-1 h-4 rounded-full bg-[var(--module-accent)] flex-shrink-0" />
            <span className="truncate">{title}</span>
          </h3>
          <div className="flex items-center gap-2 flex-shrink-0">
            {headerActions}
            <button
              type="button"
              disabled={closeDisabled}
              aria-label={t("common.dialogClose")}
              className="ui-icon-btn w-7 h-7"
              onClick={onClose}
              title={t("common.dialogClose")}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>
        {/* 主体：flex-1 + min-h-0，内容长时只滚动这里，底栏始终留在弹框内 */}
        <div className={`min-h-0 flex-1 overflow-y-auto px-4 py-4 ${bodyClass || "space-y-3"}`}>
          {children}
        </div>
        {/* 底部操作区 */}
        {footer && (
          <div className="flex shrink-0 justify-end gap-2 px-4 py-3 border-t border-white/10 rounded-b-panel">
            {footer}
          </div>
        )}
      </div>
    </div>,
    document.body
  );
}