import { Background, Controls, MiniMap, type MiniMapProps } from "@xyflow/react";

/** 各画布统一的 ReactFlow 外观参数：只收拢底纹、缩放控件与缩略图的标准样式，不接管业务交互。 */
export const CANVAS_BACKGROUND_COLOR = "#1e293b";
export const CANVAS_BACKGROUND_GAP = 24;
export const CANVAS_PRO_OPTIONS = { hideAttribution: true } as const;
export const CANVAS_FIT_VIEW_OPTIONS = { padding: 0.2, maxZoom: 1 } as const;
export const CANVAS_MINIMAP_STYLE = {
  backgroundColor: "var(--color-surface-deep)",
  border: "1px solid rgba(255,255,255,.12)",
} as const;
export const CANVAS_MINIMAP_CLASS = "!bg-slate-950/95";

/** 点阵底纹 */
export function CanvasBackground() {
  return <Background color={CANVAS_BACKGROUND_COLOR} gap={CANVAS_BACKGROUND_GAP} size={1} />;
}

/** 左下角缩放控件（统一隐藏交互提示与样式类） */
export function CanvasControls() {
  return <Controls className="canvas-flow-controls" showInteractive={false} />;
}

/** 缩略图（默认样式统一，节点着色由各画布通过 nodeColor 传入） */
export function CanvasMiniMap(props: MiniMapProps) {
  return (
    <MiniMap
      style={CANVAS_MINIMAP_STYLE}
      className={CANVAS_MINIMAP_CLASS}
      nodeStrokeColor="#0f172a"
      nodeBorderRadius={2}
      maskColor="rgba(2,6,23,0.72)"
      pannable
      zoomable
      {...props}
    />
  );
}
