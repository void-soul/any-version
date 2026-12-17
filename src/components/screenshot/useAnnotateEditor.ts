import { useEffect, useRef, useState } from "react";
import {
  annotationBounds,
  clampPointToRect,
  commit,
  createAnnotation,
  editText,
  emptyHistory,
  extrasFor,
  finishNumberArrowDrag,
  hitTestNumberArrowTip,
  hitTestTopmost,
  nextNumber,
  numberArrowTarget,
  numberRadius,
  previewNumberArrowTarget,
  recolorAnnotation,
  removeAnnotation,
  translateAnnotation,
  type Annotation,
  type DrawKind,
  type HistoryState,
  type Point,
  type Rect,
  type ToolKind,
} from "./annotationModel";
import type { EditingState } from "./AnnotationInput";
import { defaultArrowControl } from "./arrowGeometry";
import { finishArrowPointDrag, hitTestArrowHandle, previewArrowPoint } from "./arrowModel";
import { cycleColorFormat as nextColorFormat, type ColorFormat } from "./colorFormat";
import { clientToPhysical, drawAnnotateScene } from "./render";

interface AnnotateEditorOptions {
  bg: CanvasImageSource;
  crop: Rect;
  uiScale: number;
  /** 录制模式等禁止画布编辑的场景。 */
  disabled?: boolean;
  /** 外部底图源（录像回放）每更新一帧自增，驱动场景重绘。 */
  bgRevision?: number;
}

type Gesture =
  | { mode: "draw"; tool: DrawKind; start: Point }
  | { mode: "pen"; points: Point[] }
  | { mode: "move"; id: number; last: Point; snapshot: Annotation[]; bounds: Rect; moved: boolean }
  | { mode: "arrow"; id: number; snapshot: Annotation[]; last: Point; moved: boolean }
  | {
      mode: "arrowPoint";
      id: number;
      index: number;
      snapshot: Annotation[];
      last: Point;
      moved: boolean;
    }
  | { mode: "number"; ann: Annotation; start: Point; moved: boolean };

/**
 * 标注画布状态与指针手势（截图标注与贴图编辑窗口共用）。
 * 坐标均为底图像素；容器组件负责工具栏、快捷键与结果动作。
 */
export function useAnnotateEditor({
  bg,
  crop,
  uiScale,
  disabled = false,
  bgRevision = 0,
}: AnnotateEditorOptions) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const annIdRef = useRef(1);
  const gestureRef = useRef<Gesture | null>(null);
  const draftRef = useRef<Annotation | null>(null);
  const editingRef = useRef<EditingState | null>(null);
  const [history, setHistory] = useState<HistoryState>(emptyHistory);
  const [tool, setTool] = useState<ToolKind>("select");
  const [color, setColor] = useState("#ef4444");
  const [colorFormat, setColorFormat] = useState<ColorFormat>("hex");
  const [strokeWidth, setStrokeWidth] = useState(3);
  const [arrowDashed, setArrowDashed] = useState(false);
  const [arrowCurved, setArrowCurved] = useState(false);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [draft, setDraft] = useState<Annotation | null>(null);
  const [editing, setEditing] = useState<EditingState | null>(null);
  const [editingToken, setEditingToken] = useState(0);
  const tolerance = 6 * uiScale;

  useEffect(() => {
    if (!editingToken) return;
    const input = inputRef.current;
    if (!input) return;
    input.focus({ preventScroll: true });
    const current = editingRef.current;
    if (current && current.id !== null) input.select();
  }, [editingToken]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    drawAnnotateScene(ctx, {
      width: canvas.width,
      height: canvas.height,
      bg,
      crop,
      annotations: history.annotations,
      draft,
      selectedId,
      scale: uiScale,
    });
  }, [bg, crop, history.annotations, draft, selectedId, uiScale, disabled, bgRevision]);

  const updateDraft = (next: Annotation | null) => {
    draftRef.current = next;
    setDraft(next);
  };
  const updateEditing = (next: EditingState | null) => {
    editingRef.current = next;
    setEditing(next);
  };
  const startEditing = (next: EditingState) => {
    setEditingToken((value) => value + 1);
    updateEditing(next);
  };
  const cancelEditing = () => updateEditing(null);

  const buildAnnotation = (
    kind: DrawKind,
    points: Point[],
    extra: Partial<Annotation> = {},
  ): Annotation => {
    const id = annIdRef.current;
    annIdRef.current += 1;
    return createAnnotation(id, kind, points, color, strokeWidth * uiScale, {
      ...extrasFor(kind, uiScale),
      ...extra,
    });
  };

  const commitEditing = () => {
    const current = editingRef.current;
    if (!current) return;
    updateEditing(null);
    const value = current.value.trim();
    if (current.id === null) {
      if (!value) return;
      const ann = buildAnnotation("text", [{ x: current.x, y: current.y }], { text: value });
      setHistory((h) => commit(h, [...h.annotations, ann]));
      setSelectedId(ann.id);
      return;
    }
    const editId = current.id;
    setHistory((h) => editText(h, editId, value));
  };

  const pointFromEvent = (event: { clientX: number; clientY: number }): Point => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    return clientToPhysical(event, canvas);
  };

  const capturePointer = (event: React.PointerEvent<HTMLCanvasElement>) => {
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch (err) {
      console.warn("[screenshot] 捕获指针失败", err);
    }
  };

  const arrowStyle = (): Partial<Annotation> => ({ dashed: arrowDashed, curved: arrowCurved });

  const startArrowDrag = (ann: Annotation, raw: Point): boolean => {
    if (ann.kind !== "number") return false;
    const target = numberArrowTarget(ann);
    if (!target) return false;
    const tipTol = Math.max(10 * uiScale, tolerance);
    if (!hitTestNumberArrowTip(ann, raw, tipTol)) return false;
    gestureRef.current = {
      mode: "arrow",
      id: ann.id,
      snapshot: history.annotations,
      last: target,
      moved: false,
    };
    return true;
  };

  const startArrowHandleDrag = (ann: Annotation, raw: Point): boolean => {
    if (ann.kind !== "arrow") return false;
    const handleTol = Math.max(10 * uiScale, tolerance);
    const index = hitTestArrowHandle(ann, raw, handleTol);
    if (index === null) return false;
    gestureRef.current = {
      mode: "arrowPoint",
      id: ann.id,
      index,
      snapshot: history.annotations,
      last: ann.points[index],
      moved: false,
    };
    return true;
  };

  const startMove = (ann: Annotation, raw: Point) => {
    gestureRef.current = {
      mode: "move",
      id: ann.id,
      last: raw,
      snapshot: history.annotations,
      bounds: annotationBounds(ann),
      moved: false,
    };
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0 || disabled) return;
    if (editingRef.current) commitEditing();
    const raw = pointFromEvent(event);
    if (tool === "select") {
      capturePointer(event);
      const selected = history.annotations.find((item) => item.id === selectedId);
      if (selected && startArrowDrag(selected, raw)) return;
      if (selected && startArrowHandleDrag(selected, raw)) return;
      const hit = hitTestTopmost(history.annotations, raw, tolerance);
      setSelectedId(hit ? hit.id : null);
      if (hit) startMove(hit, raw);
      return;
    }
    const p = clampPointToRect(raw, crop);
    if (tool === "text") {
      // 不捕获指针、阻止默认聚焦：否则输入框刚挂载就会被画布抢走焦点并触发 blur 提交
      event.preventDefault();
      startEditing({ id: null, value: "", x: p.x, y: p.y });
      return;
    }
    capturePointer(event);
    if (tool === "arrow") {
      const selected = history.annotations.find((item) => item.id === selectedId);
      if (selected && startArrowHandleDrag(selected, raw)) return;
      for (let i = history.annotations.length - 1; i >= 0; i -= 1) {
        const ann = history.annotations[i];
        if (ann.kind !== "arrow") continue;
        if (startArrowHandleDrag(ann, raw)) {
          setSelectedId(ann.id);
          return;
        }
      }
    }
    if (tool === "number") {
      const existing = hitTestTopmost(
        history.annotations.filter((item) => item.kind === "number"),
        raw,
        tolerance,
      );
      if (existing) {
        setSelectedId(existing.id);
        if (!startArrowDrag(existing, raw)) startMove(existing, raw);
        return;
      }
      const ann = buildAnnotation("number", [p], { number: nextNumber(history.annotations) });
      gestureRef.current = { mode: "number", ann, start: p, moved: false };
      updateDraft(ann);
      return;
    }
    if (tool === "pen") {
      gestureRef.current = { mode: "pen", points: [p] };
      updateDraft(createAnnotation(-1, "pen", [p], color, strokeWidth * uiScale));
      return;
    }
    gestureRef.current = { mode: "draw", tool, start: p };
    const extra = tool === "arrow" ? arrowStyle() : extrasFor(tool, uiScale);
    const points =
      tool === "arrow" && arrowCurved ? [p, p, defaultArrowControl(p, p)] : [p, p];
    updateDraft(createAnnotation(-1, tool, points, color, strokeWidth * uiScale, extra));
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const g = gestureRef.current;
    if (!g) return;
    const raw = pointFromEvent(event);
    if (g.mode === "draw") {
      const end = clampPointToRect(raw, crop);
      const draftAnn = draftRef.current;
      if (draftAnn) {
        const points =
          draftAnn.kind === "arrow" && draftAnn.curved
            ? [g.start, end, defaultArrowControl(g.start, end)]
            : [g.start, end];
        updateDraft({ ...draftAnn, points });
      }
      return;
    }
    if (g.mode === "pen") {
      const p = clampPointToRect(raw, crop);
      const last = g.points[g.points.length - 1];
      if (Math.hypot(p.x - last.x, p.y - last.y) < 2 * uiScale) return;
      g.points.push(p);
      const draftAnn = draftRef.current;
      if (draftAnn) updateDraft({ ...draftAnn, points: [...g.points] });
      return;
    }
    if (g.mode === "number") {
      const end = clampPointToRect(raw, crop);
      if (Math.hypot(end.x - g.start.x, end.y - g.start.y) > 4 * uiScale) {
        g.moved = true;
        updateDraft({ ...g.ann, points: [g.start, end] });
      } else if (g.moved) {
        g.moved = false;
        updateDraft(g.ann);
      }
      return;
    }
    if (g.mode === "arrow") {
      const target = clampPointToRect(raw, crop);
      if (target.x === g.last.x && target.y === g.last.y) return;
      g.last = target;
      g.moved = true;
      setHistory((h) => previewNumberArrowTarget(h, g.id, target));
      return;
    }
    if (g.mode === "arrowPoint") {
      const point = clampPointToRect(raw, crop);
      if (point.x === g.last.x && point.y === g.last.y) return;
      g.last = point;
      g.moved = true;
      setHistory((h) => previewArrowPoint(h, g.id, g.index, point));
      return;
    }
    const b = g.bounds;
    const minDx = crop.x - b.x;
    const maxDx = crop.x + crop.width - (b.x + b.width);
    const minDy = crop.y - b.y;
    const maxDy = crop.y + crop.height - (b.y + b.height);
    const dx = Math.min(Math.max(raw.x - g.last.x, minDx), maxDx);
    const dy = Math.min(Math.max(raw.y - g.last.y, minDy), maxDy);
    if (dx === 0 && dy === 0) return;
    g.last = { x: g.last.x + dx, y: g.last.y + dy };
    g.bounds = { x: b.x + dx, y: b.y + dy, width: b.width, height: b.height };
    g.moved = true;
    setHistory((h) => ({
      ...h,
      annotations: h.annotations.map((a) => (a.id === g.id ? translateAnnotation(a, dx, dy) : a)),
    }));
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const g = gestureRef.current;
    gestureRef.current = null;
    if (!g) return;
    if (g.mode === "number") {
      const end = clampPointToRect(pointFromEvent(event), crop);
      updateDraft(null);
      const moved = g.moved && Math.hypot(end.x - g.start.x, end.y - g.start.y) > 4 * uiScale;
      const ann = moved ? { ...g.ann, points: [g.start, end] } : g.ann;
      setHistory((h) => commit(h, [...h.annotations, ann]));
      setSelectedId(ann.id);
      return;
    }
    if (g.mode === "draw") {
      const end = clampPointToRect(pointFromEvent(event), crop);
      updateDraft(null);
      if (Math.abs(end.x - g.start.x) < 3 * uiScale && Math.abs(end.y - g.start.y) < 3 * uiScale) {
        return;
      }
      const extra = g.tool === "arrow" ? arrowStyle() : extrasFor(g.tool, uiScale);
      const points =
        g.tool === "arrow" && arrowCurved
          ? [g.start, end, defaultArrowControl(g.start, end)]
          : [g.start, end];
      const ann = buildAnnotation(g.tool, points, extra);
      setHistory((h) => commit(h, [...h.annotations, ann]));
      setSelectedId(ann.id);
      return;
    }
    if (g.mode === "pen") {
      updateDraft(null);
      if (g.points.length < 2) return;
      const ann = buildAnnotation("pen", [...g.points]);
      setHistory((h) => commit(h, [...h.annotations, ann]));
      setSelectedId(ann.id);
      return;
    }
    if (g.mode === "arrow") {
      if (!g.moved) return;
      const end = clampPointToRect(pointFromEvent(event), crop);
      const base = g.snapshot.find((item) => item.id === g.id);
      const center = base?.points[0];
      const hide = Boolean(
        base && center && Math.hypot(end.x - center.x, end.y - center.y) <= numberRadius(base) * 0.75,
      );
      setHistory((h) => finishNumberArrowDrag(h, g.id, end, hide, g.snapshot));
      return;
    }
    if (g.mode === "arrowPoint") {
      if (!g.moved) return;
      const point = clampPointToRect(pointFromEvent(event), crop);
      setHistory((h) => finishArrowPointDrag(h, g.id, g.index, point, g.snapshot));
      return;
    }
    if (g.moved) {
      const snapshot = g.snapshot;
      setHistory((h) => ({ annotations: h.annotations, past: [...h.past, snapshot], future: [] }));
    }
  };

  const handleDoubleClick = (event: React.MouseEvent<HTMLCanvasElement>) => {
    if (tool !== "select" || disabled) return;
    const hit = hitTestTopmost(history.annotations, pointFromEvent(event), tolerance);
    if (!hit || hit.kind !== "text" || hit.points.length === 0) return;
    startEditing({ id: hit.id, value: hit.text ?? "", x: hit.points[0].x, y: hit.points[0].y });
  };

  const removeSelected = () => {
    if (selectedId === null) return;
    const id = selectedId;
    setHistory((h) => removeAnnotation(h, id));
    setSelectedId(null);
  };

  const cycleColorFormat = () => setColorFormat((current) => nextColorFormat(current));

  /** 取色结果：更新当前绘制颜色；若选中了已有标注则同时改其颜色（记入撤销历史）。 */
  const applyPickedColor = (hex: string) => {
    setColor(hex);
    if (selectedId !== null) {
      setHistory((h) => recolorAnnotation(h, selectedId, hex));
    }
  };

  return {
    canvasRef,
    inputRef,
    history,
    setHistory,
    tool,
    setTool,
    color,
    setColor,
    colorFormat,
    cycleColorFormat,
    applyPickedColor,
    strokeWidth,
    setStrokeWidth,
    arrowDashed,
    setArrowDashed,
    arrowCurved,
    setArrowCurved,
    selectedId,
    setSelectedId,
    draft,
    editing,
    editingRef,
    updateEditing,
    startEditing,
    cancelEditing,
    commitEditing,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handleDoubleClick,
    removeSelected,
  };
}
