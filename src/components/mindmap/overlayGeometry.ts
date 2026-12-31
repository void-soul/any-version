import type { LayoutDir } from "./layout";
import type { MindmapNode } from "./types";

/** 节点在画布坐标系中的矩形（x/y 为左上角）。 */
export interface NodeRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** 外框相对节点包围盒的外扩留白 */
export const BOUNDARY_PAD = 18;
/** 概要括线与节点右缘的间距 */
const SUMMARY_GAP = 26;

/** 所选节点是否拥有同一个父级（概要只用于同一父级下的同级节点）。 */
export function commonParentOf(
  ids: string[],
  byId: Map<string, MindmapNode>,
): { ok: boolean; parentId: string | null } {
  if (ids.length === 0) return { ok: false, parentId: null };
  let parentId: string | null | undefined;
  for (const id of ids) {
    const node = byId.get(id);
    if (!node) return { ok: false, parentId: null };
    const p = node.parentId ?? null;
    if (parentId === undefined) parentId = p;
    else if (parentId !== p) return { ok: false, parentId: null };
  }
  return { ok: true, parentId: parentId ?? null };
}

/** 圈住所选节点自身（不含子节点）的包围盒。 */
export function boundaryBox(
  ids: string[],
  rects: Map<string, NodeRect>,
): NodeRect | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let found = false;
  for (const id of ids) {
    const r = rects.get(id);
    if (!r) continue;
    found = true;
    minX = Math.min(minX, r.x);
    minY = Math.min(minY, r.y);
    maxX = Math.max(maxX, r.x + r.width);
    maxY = Math.max(maxY, r.y + r.height);
  }
  if (!found) return null;
  return {
    x: minX - BOUNDARY_PAD,
    y: minY - BOUNDARY_PAD,
    width: maxX - minX + BOUNDARY_PAD * 2,
    height: maxY - minY + BOUNDARY_PAD * 2,
  };
}

export interface SummaryBracket {
  /** 括线 SVG path（画布坐标） */
  d: string;
  labelX: number;
  labelY: number;
  labelTransform: string;
}

/**
 * 同一父级节点组外侧的括线（XMind 概要样式）：
 * 默认 lr 在节点右侧画竖括线，rl 在左侧，tb 在下侧，bt 在上侧；
 * 标签贴在括线中点外侧。
 */
export function summaryBracket(
  ids: string[],
  rects: Map<string, NodeRect>,
  dir: LayoutDir,
): SummaryBracket | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let found = false;
  for (const id of ids) {
    const r = rects.get(id);
    if (!r) continue;
    found = true;
    minX = Math.min(minX, r.x);
    minY = Math.min(minY, r.y);
    maxX = Math.max(maxX, r.x + r.width);
    maxY = Math.max(maxY, r.y + r.height);
  }
  if (!found) return null;
  const midX = (minX + maxX) / 2;
  const midY = (minY + maxY) / 2;

  if (dir === "tb" || dir === "bt") {
    const span = maxX - minX;
    const by = dir === "tb" ? maxY + SUMMARY_GAP : minY - SUMMARY_GAP;
    const x0 = minX + Math.min(8, span * 0.25);
    const x1 = maxX - Math.min(8, span * 0.25);
    const d =
      span >= 44
        ? dir === "tb"
          ? `M ${x0} ${maxY + 6} V ${by - 10} Q ${x0} ${by} ${x0 + 10} ${by} H ${x1 - 10} Q ${x1} ${by} ${x1} ${by - 10} V ${maxY + 6}`
          : `M ${x0} ${minY - 6} V ${by + 10} Q ${x0} ${by} ${x0 + 10} ${by} H ${x1 - 10} Q ${x1} ${by} ${x1} ${by + 10} V ${minY - 6}`
        : `M ${x0} ${dir === "tb" ? maxY + 6 : minY - 6} V ${by}`;
    return {
      d,
      labelX: midX,
      labelY: dir === "tb" ? by + 12 : by - 12,
      labelTransform: dir === "tb" ? "translate(-50%,0)" : "translate(-50%,-100%)",
    };
  }

  const span = maxY - minY;
  const bx = dir === "rl" ? minX - SUMMARY_GAP : maxX + SUMMARY_GAP;
  const y0 = minY + Math.min(8, span * 0.25);
  const y1 = maxY - Math.min(8, span * 0.25);
  const d =
    span >= 44
      ? dir === "rl"
        ? `M ${minX - 6} ${y0} H ${bx + 10} Q ${bx} ${y0} ${bx} ${y0 + 10} V ${y1 - 10} Q ${bx} ${y1} ${bx + 10} ${y1} H ${minX - 6}`
        : `M ${maxX + 6} ${y0} H ${bx - 10} Q ${bx} ${y0} ${bx} ${y0 + 10} V ${y1 - 10} Q ${bx} ${y1} ${bx - 10} ${y1} H ${maxX + 6}`
      : `M ${dir === "rl" ? minX - 6 : maxX + 6} ${midY} H ${bx}`;
  return {
    d,
    labelX: dir === "rl" ? bx - 10 : bx + 10,
    labelY: midY,
    labelTransform: dir === "rl" ? "translate(-100%,-50%)" : "translate(0,-50%)",
  };
}

/** 节点删除后从概要/外框中剔除已删节点；节点列表为空时整条标注一并删除。 */
export function stripNodeIds<T extends { nodeIds: string[] }>(
  items: T[],
  removed: Set<string>,
): T[] {
  const out: T[] = [];
  for (const item of items) {
    if (!item.nodeIds.some((id) => removed.has(id))) {
      out.push(item);
      continue;
    }
    const nodeIds = item.nodeIds.filter((id) => !removed.has(id));
    if (nodeIds.length > 0) out.push({ ...item, nodeIds });
  }
  return out;
}
