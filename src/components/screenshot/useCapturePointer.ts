import { useRef } from "react";
import type { Annotation, Point, ToolKind } from "./annotationModel";
import { hitTestTopmost } from "./annotationModel";
import { hitTestArrowHandle } from "./arrowModel";
import { clientToPhysical } from "./render";
import { hitSelectionHandle, type SelectionShape } from "./selectionShape";

interface PointerOptions {
  canvasRef: React.RefObject<HTMLCanvasElement | null>;
  picking: boolean;
  pickAt: (point: Point) => void;
  moveSample: (point: Point) => void;
  clearSample: () => void;
  recordMode: boolean;
  recorded: boolean;
  hasSelection: boolean;
  selection: SelectionShape | null;
  tool: ToolKind;
  uiScale: number;
  isEditing: boolean;
  commitEditing: () => void;
  selectedId: number | null;
  setSelectedId: (id: number | null) => void;
  annotations: Annotation[];
  polygonDraft: Point[];
  selectionHandlers: {
    down: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    move: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    up: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    doubleClick: (event: React.MouseEvent<HTMLCanvasElement>) => void;
  };
  annotateHandlers: {
    down: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    move: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    up: (event: React.PointerEvent<HTMLCanvasElement>) => void;
    doubleClick: (event: React.MouseEvent<HTMLCanvasElement>) => void;
  };
}

/** 统一界面画布指针分发：取色优先；select 工具先命中选区控制点，再命中标注，最后移动/新建选区。 */
export function useCapturePointer(options: PointerOptions) {
  const ownerRef = useRef<"selection" | "annotation" | null>(null);

  const pointFromEvent = (event: React.PointerEvent<HTMLCanvasElement>): Point => {
    const canvas = options.canvasRef.current;
    return canvas ? clientToPhysical(event, canvas) : { x: 0, y: 0 };
  };

  const onPointerDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (options.picking) {
      event.preventDefault();
      if (event.button === 0) options.pickAt(pointFromEvent(event));
      return;
    }
    if (event.button !== 0 || options.recordMode) return;
    if (options.isEditing) options.commitEditing();
    ownerRef.current = null;
    if (!options.hasSelection || !options.selection) {
      ownerRef.current = "selection";
      options.selectionHandlers.down(event);
      return;
    }
    if (options.recorded || options.tool !== "select") {
      ownerRef.current = "annotation";
      options.annotateHandlers.down(event);
      return;
    }
    const p = pointFromEvent(event);
    if (hitSelectionHandle(options.selection, p, Math.max(8, 8 * options.uiScale))) {
      if (options.selectedId !== null) options.setSelectedId(null);
      ownerRef.current = "selection";
      options.selectionHandlers.down(event);
      return;
    }
    const tolerance = 6 * options.uiScale;
    const selected = options.annotations.find((item) => item.id === options.selectedId);
    const arrowHandle =
      selected && selected.kind === "arrow"
        ? hitTestArrowHandle(selected, p, Math.max(10 * options.uiScale, tolerance)) !== null
        : false;
    if (arrowHandle || hitTestTopmost(options.annotations, p, tolerance)) {
      ownerRef.current = "annotation";
      options.annotateHandlers.down(event);
      return;
    }
    if (options.selectedId !== null) options.setSelectedId(null);
    ownerRef.current = "selection";
    options.selectionHandlers.down(event);
  };

  const onPointerMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (options.picking) {
      options.moveSample(pointFromEvent(event));
      return;
    }
    const owner = ownerRef.current;
    if (owner === "annotation") {
      options.annotateHandlers.move(event);
      return;
    }
    if (owner === "selection") {
      options.selectionHandlers.move(event);
      return;
    }
    if (!options.recorded && !options.recordMode && (options.tool === "select" || !options.hasSelection)) {
      options.selectionHandlers.move(event);
    }
  };

  const onPointerUp = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (options.picking) return;
    const owner = ownerRef.current;
    ownerRef.current = null;
    if (owner === "annotation") options.annotateHandlers.up(event);
    else if (owner === "selection") options.selectionHandlers.up(event);
  };

  const onDoubleClick = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (options.picking || options.recordMode) return;
    if (options.polygonDraft.length > 0) {
      options.selectionHandlers.doubleClick(event);
      return;
    }
    if (options.hasSelection && (options.recorded || options.tool === "select")) {
      options.annotateHandlers.doubleClick(event);
    }
  };

  const onPointerLeave = () => {
    if (options.picking) options.clearSample();
  };

  return { onPointerDown, onPointerMove, onPointerUp, onDoubleClick, onPointerLeave };
}
