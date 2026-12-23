/**
 * 行尾悬停操作按钮的容器样式（父级需要 `group relative`）。
 *
 * 用不参与布局的浮层 + 透明度切换，而不是 `hidden group-hover:flex`：后者会在鼠标
 * 移入时插入元素，挤动同一行的文字与计数，鼠标扫过列表时看起来就是「抖动」。
 */
export const HOVER_ACTIONS =
  "pointer-events-none absolute right-1 top-1/2 z-10 flex -translate-y-1/2 items-center gap-0.5 rounded-ctl bg-[var(--color-surface-panel)] opacity-0 group-hover:pointer-events-auto group-hover:opacity-100 group-has-[:focus-visible]:pointer-events-auto group-has-[:focus-visible]:opacity-100";
