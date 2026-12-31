import type { Node } from "@xyflow/react";
import { ViewportPortal } from "@xyflow/react";
import { useTranslation } from "react-i18next";
import type { LayoutDir } from "./layout";
import type { MindmapBoundary, MindmapSummary } from "./types";
import { boundaryBox, summaryBracket, type NodeRect } from "./overlayGeometry";

const DEFAULT_COLOR = "#34d399";

/** 概要括线与外框的渲染层：挂在 React Flow 视口内，按节点当前坐标实时计算位置。 */
export function MindmapGroupOverlay({
  summaries,
  boundaries,
  nodes,
  dir,
  onEditSummary,
  onEditBoundary,
}: {
  summaries: MindmapSummary[];
  boundaries: MindmapBoundary[];
  nodes: Node[];
  dir: LayoutDir;
  onEditSummary: (item: MindmapSummary, e: React.MouseEvent) => void;
  onEditBoundary: (item: MindmapBoundary, e: React.MouseEvent) => void;
}) {
  const { t } = useTranslation();
  if (summaries.length === 0 && boundaries.length === 0) return null;
  const rects = new Map<string, NodeRect>();
  for (const n of nodes) {
    if (n.id.startsWith("sticker-")) continue;
    rects.set(n.id, {
      x: n.position.x,
      y: n.position.y,
      width: n.measured?.width ?? 200,
      height: n.measured?.height ?? 90,
    });
  }
  return (
    <ViewportPortal>
      <div style={{ position: "absolute", left: 0, top: 0, width: 0, height: 0, pointerEvents: "none" }}>
        {boundaries.map((b) => {
          const box = boundaryBox(b.nodeIds, rects);
          if (!box) return null;
          const color = b.color || DEFAULT_COLOR;
          return (
            <div key={b.id}>
              <div style={{
                position: "absolute", left: box.x, top: box.y, width: box.width, height: box.height,
                border: `1.5px dashed ${color}`, borderRadius: 14,
                background: `color-mix(in srgb, ${color} 8%, transparent)`, pointerEvents: "none",
              }} />
              <button type="button"
                className="nodrag nopan rounded border px-1.5 py-0.5 text-micro shadow backdrop-blur"
                style={{
                  position: "absolute", left: box.x + 12, top: box.y, transform: "translateY(-50%)",
                  pointerEvents: "all", borderColor: `${color}88`,
                  backgroundColor: "color-mix(in srgb, var(--color-surface-panel) 92%, transparent)", color,
                }}
                title={t("mindmap.boundaryLabelTitle")}
                onClick={(e) => { e.stopPropagation(); onEditBoundary(b, e); }}>
                {b.label || t("mindmap.boundaryDefaultLabel")}
              </button>
            </div>
          );
        })}
        <svg style={{ position: "absolute", left: 0, top: 0, overflow: "visible", pointerEvents: "none" }} width={1} height={1}>
          {summaries.map((s) => {
            const br = summaryBracket(s.nodeIds, rects, dir);
            if (!br) return null;
            return <path key={s.id} d={br.d} fill="none" stroke={s.color || DEFAULT_COLOR} strokeWidth={2} strokeLinecap="round" />;
          })}
        </svg>
        {summaries.map((s) => {
          const br = summaryBracket(s.nodeIds, rects, dir);
          if (!br) return null;
          const color = s.color || DEFAULT_COLOR;
          return (
            <button key={s.id} type="button"
              className="nodrag nopan rounded-full border px-1.5 py-0.5 text-micro shadow backdrop-blur"
              style={{
                position: "absolute", left: br.labelX, top: br.labelY, transform: br.labelTransform,
                pointerEvents: "all", borderColor: `${color}88`,
                backgroundColor: "color-mix(in srgb, var(--color-surface-panel) 92%, transparent)", color,
              }}
              title={t("mindmap.summaryLabelTitle")}
              onClick={(e) => { e.stopPropagation(); onEditSummary(s, e); }}>
              {s.label || t("mindmap.summaryDefaultLabel")}
            </button>
          );
        })}
      </div>
    </ViewportPortal>
  );
}
