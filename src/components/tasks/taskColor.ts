import type { CSSProperties } from "react";

/** 任务背景色预设（深色主题下低透明度也保持可读）。 */
export const TASK_COLOR_PRESETS = [
  "#38bdf8",
  "#34d399",
  "#fbbf24",
  "#fb7185",
  "#a78bfa",
  "#f472b6",
  "#fb923c",
  "#2dd4bf",
] as const;

/** 校验 #rgb / #rrggbb，返回规范化为小写的 #rrggbb；不合法返回 null。 */
export function normalizeTaskColor(value: string | null | undefined): string | null {
  if (!value) return null;
  const match = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value.trim());
  if (!match) return null;
  const body = match[1].toLowerCase();
  const full = body.length === 3 ? body.split("").map((c) => c + c).join("") : body;
  return `#${full}`;
}

function hexToRgba(hex: string, alpha: number): string {
  const body = hex.slice(1);
  const r = parseInt(body.slice(0, 2), 16);
  const g = parseInt(body.slice(2, 4), 16);
  const b = parseInt(body.slice(4, 6), 16);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** 任务行（左侧列表 / 桌面小组件）的背景着色；未设背景色返回 undefined。 */
export function taskRowStyle(color: string | null | undefined, selected = false): CSSProperties | undefined {
  const hex = normalizeTaskColor(color);
  if (!hex) return undefined;
  if (selected) return { backgroundColor: hexToRgba(hex, 0.34) };
  return { backgroundColor: hexToRgba(hex, 0.2), borderColor: hexToRgba(hex, 0.35) };
}
