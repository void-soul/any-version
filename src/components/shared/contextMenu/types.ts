/** 右键菜单条目；同一分组内的条目放在一个数组里，分组之间画分隔线。 */
export interface ContextEntry {
  label: string;
  run: () => void;
  /** 内联 SVG（取自页面上对应按钮的图标） */
  iconHtml?: string;
  /** 右侧灰色补充说明，如快捷键 */
  hint?: string;
  danger?: boolean;
  disabled?: boolean;
  checked?: boolean;
}

export type ContextSection = ContextEntry[];
