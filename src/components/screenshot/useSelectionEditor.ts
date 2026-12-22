import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Point, Rect } from "./annotationModel";
import type { ScreenshotMonitor } from "./api";
import { clientToPhysical } from "./render";
import { pickWindowAt, rectFromPoints, type LocalWindow } from "./selectionGeometry";
import {
  MIN_SELECTION_SIZE,
  convertSelectionKind,
  ellipseSelection,
  handleResizeBounds,
  hitSelectionHandle,
  moveSelection,
  polygonSelection,
  rectSelection,
  scaleSelectionToBounds,
  selectionBounds,
  setSelectionCornerRadius,
  shapeContains,
  type SelectionHandle,
  type SelectionKind,
  type SelectionShape,
  type SizeField,
} from "./selectionShape";

type Gesture =
  | { mode: "drag"; start: Point; kind: "rect" | "ellipse" }
  | { mode: "lasso"; points: Point[] }
  | { mode: "move"; start: Point; shape: SelectionShape }
  | { mode: "resize"; start: Point; handle: SelectionHandle; shape: SelectionShape };

export interface SelectionEditorOptions {
  monitor: ScreenshotMonitor;
  windows: LocalWindow[];
  uiScale: number;
  canvasRef: React.RefObject<HTMLCanvasElement | null>;
  /** 取色模式激活时不响应选区交互。 */
  picking: boolean;
  /** 外层统一展示的提示信息（空串清除）。 */
  notify: (message: string, isError: boolean) => void;
  /** 新选区真正生效（拖拽/套索/多边形闭合/窗口吸附）时回调，用于清空旧标注。 */
  onNewSelection?: () => void;
}

function handleCursor(handle: SelectionHandle): string {
  switch (handle) {
    case "nw":
    case "se":
      return "nwse-resize";
    case "ne":
    case "sw":
      return "nesw-resize";
    case "n":
    case "s":
      return "ns-resize";
    default:
      return "ew-resize";
  }
}

/**
 * 选择阶段选区状态：新建（矩形/椭圆/自由套索/多边形）、拖动平移、8 控制点缩放、
 * 形状与圆角调整，以及数字输入框提交的尺寸修改。坐标均为显示器物理像素。
 */
export function useSelectionEditor({
  monitor,
  windows,
  uiScale,
  canvasRef,
  picking,
  notify,
  onNewSelection,
}: SelectionEditorOptions) {
  const { t } = useTranslation();
  const [selection, setSelection] = useState<SelectionShape | null>(null);
  const [kind, setKindState] = useState<SelectionKind>("rect");
  const [polygonDraft, setPolygonDraft] = useState<Point[]>([]);
  const [polygonHover, setPolygonHover] = useState<Point | null>(null);
  const [creating, setCreating] = useState(false);
  const [hovered, setHovered] = useState<LocalWindow | null>(null);
  const [cursor, setCursor] = useState("crosshair");
  const gestureRef = useRef<Gesture | null>(null);
  const movedRef = useRef(false);
  const createdRef = useRef(false);
  const previousRef = useRef<SelectionShape | null>(null);
  const selectionRef = useRef<SelectionShape | null>(null);
  const draftRef = useRef<Point[]>([]);
  const kindRef = useRef<SelectionKind>("rect");

  const area = { width: monitor.width, height: monitor.height };
  const handleTolerance = Math.max(8, 8 * uiScale);
  const dragThreshold = 4 * uiScale;

  const applySelection = (next: SelectionShape | null) => {
    selectionRef.current = next;
    setSelection(next);
  };
  const updateDraft = (points: Point[]) => {
    draftRef.current = points;
    setPolygonDraft(points);
  };
  const applyKind = (next: SelectionKind) => {
    kindRef.current = next;
    setKindState(next);
  };
  const canSnapWindow = () => kindRef.current === "rect" || kindRef.current === "ellipse";

  const toPoint = (event: { clientX: number; clientY: number }): Point => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    const p = clientToPhysical(event, canvas);
    return {
      x: Math.min(Math.max(0, p.x), monitor.width),
      y: Math.min(Math.max(0, p.y), monitor.height),
    };
  };

  const dragRect = (start: Point, p: Point, square: boolean): Rect => {
    if (!square) return rectFromPoints(start, p, monitor.width, monitor.height);
    const dx = p.x - start.x;
    const dy = p.y - start.y;
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    return rectFromPoints(
      start,
      { x: start.x + (dx < 0 ? -side : side), y: start.y + (dy < 0 ? -side : side) },
      monitor.width,
      monitor.height,
    );
  };

  const closePolygonDraft = (): boolean => {
    const points = draftRef.current;
    updateDraft([]);
    setPolygonHover(null);
    setCreating(false);
    if (points.length < 3) return false;
    const shape = polygonSelection(points, "polygon");
    const b = selectionBounds(shape);
    if (b.width < MIN_SELECTION_SIZE || b.height < MIN_SELECTION_SIZE) {
      notify(t("screenshot.selectionTooSmall"), true);
      return false;
    }
    applySelection(shape);
    onNewSelection?.();
    return true;
  };

  const cancelPolygonDraft = () => {
    updateDraft([]);
    setPolygonHover(null);
    setCreating(false);
  };

  /** 切换形状：有选区时按外接矩形转换当前选区，同时作为后续新建选区的形状。 */
  const changeKind = (next: SelectionKind) => {
    cancelPolygonDraft();
    applyKind(next);
    const current = selectionRef.current;
    if (current) applySelection(convertSelectionKind(current, next));
  };

  const setCornerRadius = (radius: number) => {
    const current = selectionRef.current;
    if (!current) return;
    applySelection(setSelectionCornerRadius(current, radius));
  };

  const setBoundsField = (field: SizeField, value: number) => {
    const current = selectionRef.current;
    if (!current) return;
    const b = selectionBounds(current);
    if (field === "x") {
      const nextX = Math.min(Math.max(0, value), Math.max(0, area.width - b.width));
      applySelection(moveSelection(current, nextX - b.x, 0, area));
      return;
    }
    if (field === "y") {
      const nextY = Math.min(Math.max(0, value), Math.max(0, area.height - b.height));
      applySelection(moveSelection(current, 0, nextY - b.y, area));
      return;
    }
    const next: Rect = { ...b };
    if (field === "width") {
      next.width = Math.min(
        Math.max(MIN_SELECTION_SIZE, value),
        Math.max(MIN_SELECTION_SIZE, area.width - b.x),
      );
    } else {
      next.height = Math.min(
        Math.max(MIN_SELECTION_SIZE, value),
        Math.max(MIN_SELECTION_SIZE, area.height - b.y),
      );
    }
    applySelection(scaleSelectionToBounds(current, next));
  };

  /** Esc / 右键逐级返回：取消进行中的手势/多边形草稿 → 清除选区 → 返回 cancel 由外层取消截图。 */
  const handleBack = (): "consumed" | "cancel" => {
    if (gestureRef.current) {
      gestureRef.current = null;
      movedRef.current = false;
      setCreating(false);
      applySelection(null);
      setHovered(null);
      setCursor("crosshair");
      return "consumed";
    }
    if (draftRef.current.length > 0) {
      if (draftRef.current.length >= 3) closePolygonDraft();
      else cancelPolygonDraft();
      return "consumed";
    }
    if (selectionRef.current) {
      applySelection(null);
      setHovered(null);
      return "consumed";
    }
    return "cancel";
  };

  /** Enter：闭合多边形草稿；其余情况不消费（选区与标注同屏，无需确认进入标注）。 */
  const handleEnter = (): boolean => {
    if (draftRef.current.length > 0) {
      if (draftRef.current.length >= 3) closePolygonDraft();
      return true;
    }
    return false;
  };

  /** 绘制多边形时 Backspace/Delete 撤销上一个顶点。 */
  const removeLastDraftPoint = (): boolean => {
    if (draftRef.current.length === 0) return false;
    const next = draftRef.current.slice(0, -1);
    if (next.length === 0) cancelPolygonDraft();
    else updateDraft(next);
    return true;
  };

  const reset = () => {
    gestureRef.current = null;
    movedRef.current = false;
    applySelection(null);
    cancelPolygonDraft();
    setHovered(null);
    setCursor("crosshair");
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (picking || event.button !== 0) return;
    const p = toPoint(event);
    notify("", false);

    if (draftRef.current.length > 0) {
      const draft = draftRef.current;
      const first = draft[0];
      const last = draft[draft.length - 1];
      if (draft.length >= 3 && Math.hypot(p.x - first.x, p.y - first.y) <= 6 * uiScale) {
        closePolygonDraft();
        return;
      }
      if (Math.hypot(p.x - last.x, p.y - last.y) > 3 * uiScale) updateDraft([...draft, p]);
      setPolygonHover(p);
      return;
    }

    const current = selectionRef.current;
    if (current) {
      const handle = hitSelectionHandle(current, p, handleTolerance);
      if (handle) {
        event.currentTarget.setPointerCapture(event.pointerId);
        gestureRef.current = { mode: "resize", start: p, handle, shape: current };
        movedRef.current = false;
        setCursor(handleCursor(handle));
        return;
      }
      if (shapeContains(current, p)) {
        event.currentTarget.setPointerCapture(event.pointerId);
        gestureRef.current = { mode: "move", start: p, shape: current };
        movedRef.current = false;
        setCursor("move");
        return;
      }
    }

    if (kindRef.current === "polygon") {
      applySelection(null);
      setHovered(null);
      updateDraft([p]);
      setPolygonHover(p);
      setCreating(true);
      setCursor("crosshair");
      return;
    }

    event.currentTarget.setPointerCapture(event.pointerId);
    movedRef.current = false;
    createdRef.current = false;
    previousRef.current = current;
    setHovered(null);
    if (!current) applySelection(null);
    setCreating(true);
    setCursor("crosshair");
    if (kindRef.current === "free") {
      gestureRef.current = { mode: "lasso", points: [p] };
      return;
    }
    gestureRef.current = {
      mode: "drag",
      start: p,
      kind: kindRef.current === "ellipse" ? "ellipse" : "rect",
    };
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (picking) return;
    const p = toPoint(event);
    const g = gestureRef.current;
    if (!g) {
      if (draftRef.current.length > 0) {
        setPolygonHover(p);
        return;
      }
      const current = selectionRef.current;
      const snap = canSnapWindow();
      if (current) {
        const handle = hitSelectionHandle(current, p, handleTolerance);
        const inside = !handle && shapeContains(current, p);
        setHovered(handle || inside || !snap ? null : pickWindowAt(windows, p));
        setCursor(handle ? handleCursor(handle) : inside ? "move" : "crosshair");
        return;
      }
      setHovered(snap ? pickWindowAt(windows, p) : null);
      setCursor("crosshair");
      return;
    }
    if (g.mode === "drag") {
      if (!movedRef.current && Math.hypot(p.x - g.start.x, p.y - g.start.y) > dragThreshold) {
        movedRef.current = true;
      }
      if (!movedRef.current) return;
      const rect = dragRect(g.start, p, event.shiftKey);
      createdRef.current = true;
      applySelection(g.kind === "ellipse" ? ellipseSelection(rect) : rectSelection(rect));
      return;
    }
    if (g.mode === "lasso") {
      if (!movedRef.current) {
        const origin = g.points[0];
        if (Math.hypot(p.x - origin.x, p.y - origin.y) <= dragThreshold) return;
        movedRef.current = true;
      }
      const last = g.points[g.points.length - 1];
      if (Math.hypot(p.x - last.x, p.y - last.y) < 2 * uiScale) return;
      g.points.push(p);
      createdRef.current = true;
      applySelection(polygonSelection(g.points, "free"));
      return;
    }
    movedRef.current = true;
    if (g.mode === "move") {
      applySelection(moveSelection(g.shape, p.x - g.start.x, p.y - g.start.y, area));
      return;
    }
    const nextBounds = handleResizeBounds(
      selectionBounds(g.shape),
      g.handle,
      p.x - g.start.x,
      p.y - g.start.y,
      {
        minSize: MIN_SELECTION_SIZE,
        maxWidth: monitor.width,
        maxHeight: monitor.height,
        keepAspect: event.shiftKey,
      },
    );
    applySelection(scaleSelectionToBounds(g.shape, nextBounds));
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (picking || event.button !== 0) return;
    const g = gestureRef.current;
    if (!g) return;
    gestureRef.current = null;
    const p = toPoint(event);

    if (g.mode === "drag") {
      setCreating(false);
      if (!movedRef.current || !createdRef.current || Math.hypot(p.x - g.start.x, p.y - g.start.y) <= dragThreshold) {
        const hit = canSnapWindow() ? pickWindowAt(windows, p) : null;
        if (hit) {
          applyKind("rect");
          applySelection(rectSelection(hit.rect));
          onNewSelection?.();
          setHovered(null);
        } else if (!previousRef.current) {
          applySelection(null);
          notify(t("screenshot.selectionHint"), false);
        }
        return;
      }
      const rect = dragRect(g.start, p, event.shiftKey);
      if (rect.width < MIN_SELECTION_SIZE || rect.height < MIN_SELECTION_SIZE) {
        if (previousRef.current) {
          applySelection(previousRef.current);
        } else {
          applySelection(null);
          notify(t("screenshot.selectionTooSmall"), true);
        }
        return;
      }
      applySelection(g.kind === "ellipse" ? ellipseSelection(rect) : rectSelection(rect));
      onNewSelection?.();
      return;
    }
    if (g.mode === "lasso") {
      setCreating(false);
      const shape = polygonSelection(g.points, "free");
      const b = selectionBounds(shape);
      if (g.points.length < 3 || b.width < MIN_SELECTION_SIZE || b.height < MIN_SELECTION_SIZE) {
        if (previousRef.current) {
          applySelection(previousRef.current);
        } else {
          applySelection(null);
          if (movedRef.current) notify(t("screenshot.selectionTooSmall"), true);
          else notify(t("screenshot.selectionHint"), false);
        }
        return;
      }
      applySelection(shape);
      onNewSelection?.();
      return;
    }
    const current = selectionRef.current;
    const handle = current ? hitSelectionHandle(current, p, handleTolerance) : null;
    setCursor(
      handle ? handleCursor(handle) : current && shapeContains(current, p) ? "move" : "crosshair",
    );
  };

  const handleDoubleClick = (_event: React.MouseEvent<HTMLCanvasElement>) => {
    if (picking) return;
    if (draftRef.current.length >= 3) closePolygonDraft();
  };

  return {
    selection,
    kind,
    polygonDraft,
    polygonHover,
    creating,
    hovered,
    cursor,
    changeKind,
    setCornerRadius,
    setBoundsField,
    handleBack,
    handleEnter,
    removeLastDraftPoint,
    reset,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handleDoubleClick,
  };
}
