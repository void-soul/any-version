import { treeLayout, type TreeLayoutDir } from "../../utils/treeLayout";
import type { TaskStep } from "./types";

/** 虚拟根节点 id（画布根卡片显示任务标题，数据库中一级步骤的 parentId 仍为 null）。 */
export const STEP_ROOT_ID = "__steps_root__";
export const STEP_MAX_CHARS = 120;

export interface StepPoint {
  x: number;
  y: number;
}

/** 单行规范化：折叠换行与多余空白，并按字符数截断到 120。 */
export function normalizeStepInput(raw: string): string {
  const collapsed = raw.replace(/\s+/g, " ").trim();
  return Array.from(collapsed).slice(0, STEP_MAX_CHARS).join("");
}

/** 构造含虚拟根的 treeLayout 输入；孤儿父引用或自引用统一归到虚拟根下。 */
export function stepLayoutNodes(
  steps: TaskStep[],
): Array<{ id: string; parentId: string | null }> {
  const ids = new Set(steps.map((s) => s.id));
  const out: Array<{ id: string; parentId: string | null }> = [
    { id: STEP_ROOT_ID, parentId: null },
  ];
  for (const s of steps) {
    const pid =
      s.parentId && ids.has(s.parentId) && s.parentId !== s.id ? s.parentId : STEP_ROOT_ID;
    out.push({ id: s.id, parentId: pid });
  }
  return out;
}

/** 思维导图同源树布局（尺寸常量与步骤单行卡片宽度对齐）。 */
export function computeStepAutoLayout(
  steps: TaskStep[],
  dir: TreeLayoutDir = "lr",
): { positions: Map<string, StepPoint>; rootPosition: StepPoint } {
  const pos = treeLayout(stepLayoutNodes(steps), dir, undefined, {
    cardW: 208,
    cardH: 42,
    levelGap: 56,
    stackGap: 18,
  });
  const positions = new Map<string, StepPoint>();
  for (const s of steps) {
    const p = pos.get(s.id);
    if (p) positions.set(s.id, p);
  }
  return {
    positions,
    rootPosition: pos.get(STEP_ROOT_ID) ?? { x: 0, y: 0 },
  };
}

/** 手动拖动坐标优先；未拖动过的节点用自动树布局坐标。 */
export function resolveStepPosition(step: TaskStep, auto: StepPoint): StepPoint {
  if (
    step.posX !== null &&
    step.posY !== null &&
    Number.isFinite(step.posX) &&
    Number.isFinite(step.posY)
  ) {
    return { x: step.posX, y: step.posY };
  }
  return auto;
}

/** 收集某步骤连同全部后代的 id（带 visited 防环，供删除确认提示使用）。 */
export function collectStepSubtreeIds(steps: TaskStep[], rootId: string): string[] {
  const children = new Map<string, string[]>();
  for (const s of steps) {
    if (!s.parentId) continue;
    const list = children.get(s.parentId) ?? [];
    list.push(s.id);
    children.set(s.parentId, list);
  }
  const out: string[] = [];
  const seen = new Set<string>([rootId]);
  const queue = [rootId];
  while (queue.length) {
    const cur = queue.shift()!;
    out.push(cur);
    for (const kid of children.get(cur) ?? []) {
      if (seen.has(kid)) continue;
      seen.add(kid);
      queue.push(kid);
    }
  }
  return out;
}
