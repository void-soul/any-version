import { useEffect } from "react";
import type { Annotation, Point, Rect, ToolKind } from "./annotationModel";
import { ACCENT, drawAnnotateScene, drawSelectScene, drawSizeLabel } from "./render";
import type { LocalWindow } from "./selectionGeometry";
import { drawSelectionHandles } from "./selectionRender";
import { selectionBounds, type SelectionShape } from "./selectionShape";

interface SceneOptions {
  canvasRef: React.RefObject<HTMLCanvasElement | null>;
  hasSelection: boolean;
  selection: SelectionShape | null;
  bg: CanvasImageSource;
  crop: Rect;
  annotations: Annotation[];
  draft: Annotation | null;
  selectedId: number | null;
  uiScale: number;
  recorded: boolean;
  recordMode: boolean;
  tool: ToolKind;
  hovered: LocalWindow | null;
  polygonDraft: Point[];
  polygonHover: Point | null;
  creating: boolean;
  bgRevision: number;
}

/** 统一画布绘制：有选区时绘制标注场景与选区控制点，框选/草稿阶段绘制选择场景与尺寸提示。 */
export function useCaptureScene(options: SceneOptions) {
  const {
    canvasRef,
    hasSelection,
    selection,
    bg,
    crop,
    annotations,
    draft,
    selectedId,
    uiScale,
    recorded,
    recordMode,
    tool,
    hovered,
    polygonDraft,
    polygonHover,
    creating,
    bgRevision,
  } = options;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    if (hasSelection && selection) {
      drawAnnotateScene(ctx, {
        width: canvas.width,
        height: canvas.height,
        bg,
        crop,
        shape: selection,
        annotations,
        draft,
        selectedId,
        scale: uiScale,
      });
      if (!recorded && !recordMode && tool === "select") {
        drawSelectionHandles(ctx, selection, uiScale, ACCENT);
      }
      return;
    }
    drawSelectScene(ctx, {
      width: canvas.width,
      height: canvas.height,
      bg,
      selection,
      hovered,
      scale: uiScale,
      polygonDraft,
      polygonHover,
    });
    if (selection && creating) {
      drawSizeLabel(ctx, selectionBounds(selection), canvas.width, canvas.height, uiScale);
    }
  }, [
    canvasRef,
    hasSelection,
    selection,
    bg,
    crop,
    annotations,
    draft,
    selectedId,
    uiScale,
    recorded,
    recordMode,
    tool,
    hovered,
    polygonDraft,
    polygonHover,
    creating,
    bgRevision,
  ]);
}
