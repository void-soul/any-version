import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  MarkerType,
  Position,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  type Edge,
  type Node,
  type NodeChangeset,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import {
  CornerDownRight,
  GitBranchPlus,
  ListTree,
  Maximize2,
  MoveHorizontal,
  MoveVertical,
  Pencil,
  Trash2,
  Workflow,
} from "lucide-react";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { CANVAS_FIT_VIEW_OPTIONS, CANVAS_PRO_OPTIONS, CanvasBackground, CanvasControls } from "../shared/CanvasChrome";
import { scheduleFitView } from "../../utils/canvasViewport";
import { reportInvokeError } from "../../utils/invokeOrReport";
import type { TreeLayoutDir } from "../../utils/treeLayout";
import { tasksApi, type TaskContact, type TaskStep } from "./types";
import {
  STEP_ROOT_ID,
  collectStepSubtreeIds,
  computeStepAutoLayout,
  normalizeStepInput,
  resolveStepPosition,
} from "./taskSteps";
import { stepNodeTypes, type StepFlowData } from "./TaskStepFlowNode";

type FlowNode = Node<StepFlowData>;

const DRAFT_ID = "__draft_step__";

interface TaskStepsSectionProps {
  taskId: string;
  taskTitle: string;
  steps: TaskStep[];
  legacyContacts: TaskContact[];
  onChanged: () => void;
}

export function TaskStepsSection(props: TaskStepsSectionProps) {
  return (
    <ReactFlowProvider>
      <TaskStepsCanvas {...props} />
    </ReactFlowProvider>
  );
}

function TaskStepsCanvas({
  taskId,
  taskTitle,
  steps,
  legacyContacts,
  onChanged,
}: TaskStepsSectionProps) {
  const { t } = useTranslation();
  const { fitView } = useReactFlow<FlowNode, Edge>();
  const [dir, setDir] = useState<TreeLayoutDir>("lr");
  const [selectedId, setSelectedId] = useState<string>(STEP_ROOT_ID);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftParent, setDraftParent] = useState<string | null | undefined>(undefined);
  const [posOverrides, setPosOverrides] = useState<Record<string, { x: number; y: number }>>({});
  const [nodes, setNodes] = useState<FlowNode[]>([]);
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState<TaskStep | null>(null);

  const hasDraft = draftParent !== undefined;
  const selectedStep = steps.find((s) => s.id === selectedId) ?? null;

  const computed = useMemo(() => {
    const layoutList: TaskStep[] = hasDraft
      ? [
          ...steps,
          {
            id: DRAFT_ID,
            taskId,
            parentId: draftParent ?? null,
            text: "",
            sortOrder: Number.MAX_SAFE_INTEGER,
            posX: null,
            posY: null,
            createdAt: "",
            updatedAt: "",
          },
        ]
      : steps;
    return computeStepAutoLayout(layoutList, dir);
  }, [steps, taskId, hasDraft, draftParent, dir]);

  const flowNodes = useMemo<FlowNode[]>(() => {
    const horizontal = dir === "lr";
    const targetPosition = horizontal ? Position.Left : Position.Top;
    const sourcePosition = horizontal ? Position.Right : Position.Bottom;

    const commitEdit = (id: string, text: string) => {
      const clean = normalizeStepInput(text);
      if (id === DRAFT_ID) {
        setDraftParent(undefined);
        setEditingId(null);
        if (!clean || busy) return;
        setBusy(true);
        tasksApi
          .addStep(taskId, draftParent ?? null, clean)
          .then((created) => {
            setSelectedId(created.id);
            onChanged();
          })
          .catch((err) => reportInvokeError(err, { context: "tasks.addStep", notify: true }))
          .finally(() => setBusy(false));
        return;
      }
      const old = steps.find((s) => s.id === id);
      setEditingId(null);
      if (!clean || !old || old.text === clean || busy) return;
      setBusy(true);
      tasksApi
        .updateStep(id, clean)
        .then(() => onChanged())
        .catch((err) => reportInvokeError(err, { context: "tasks.updateStep", notify: true }))
        .finally(() => setBusy(false));
    };

    const rootNode: FlowNode = {
      id: STEP_ROOT_ID,
      type: "taskStep",
      position: computed.rootPosition,
      draggable: false,
      sourcePosition,
      targetPosition,
      data: {
        text: taskTitle,
        isRoot: true,
        editing: false,
        selected: selectedId === STEP_ROOT_ID,
        targetPosition,
        sourcePosition,
        onCommit: commitEdit,
        onCancelEdit: () => setEditingId(null),
      },
    };

    const stepNodes: FlowNode[] = steps.map((s) => ({
      id: s.id,
      type: "taskStep",
      position: posOverrides[s.id] ?? resolveStepPosition(s, computed.positions.get(s.id) ?? { x: 0, y: 0 }),
      sourcePosition,
      targetPosition,
      data: {
        text: s.text,
        isRoot: false,
        editing: editingId === s.id,
        selected: selectedId === s.id,
        targetPosition,
        sourcePosition,
        onCommit: commitEdit,
        onCancelEdit: () => setEditingId(null),
      },
    }));

    if (hasDraft) {
      stepNodes.push({
        id: DRAFT_ID,
        type: "taskStep",
        position: computed.positions.get(DRAFT_ID) ?? { x: 0, y: 0 },
        sourcePosition,
        targetPosition,
        data: {
          text: "",
          isRoot: false,
          editing: true,
          selected: true,
          targetPosition,
          sourcePosition,
          onCommit: commitEdit,
          onCancelEdit: () => {
            setDraftParent(undefined);
            setEditingId(null);
          },
        },
      });
    }
    return [rootNode, ...stepNodes];
  }, [steps, taskTitle, dir, selectedId, editingId, hasDraft, draftParent, posOverrides, computed, taskId, busy, onChanged]);

  useEffect(() => {
    setNodes(flowNodes);
  }, [flowNodes]);

  useEffect(() => {
    setPosOverrides({});
    setSelectedId(STEP_ROOT_ID);
    setEditingId(null);
    setDraftParent(undefined);
  }, [taskId]);

  const edges = useMemo<Edge[]>(() => {
    const ids = new Set(steps.map((s) => s.id));
    const link = (src: string, dst: string): Edge => {
      const active = selectedId === dst || (src === STEP_ROOT_ID && selectedId === STEP_ROOT_ID);
      return {
        id: `e-${src}-${dst}`,
        source: src,
        target: dst,
        markerEnd: { type: MarkerType.ArrowClosed, width: 14, height: 14, color: active ? "var(--module-accent)" : "#64748b" },
        style: {
          stroke: active ? "var(--module-accent)" : "#64748b",
          strokeWidth: active ? 1.8 : 1.3,
          opacity: active ? 0.95 : 0.6,
        },
      };
    };
    const out = steps.map((s) =>
      link(s.parentId && ids.has(s.parentId) ? s.parentId : STEP_ROOT_ID, s.id),
    );
    if (hasDraft) out.push(link(draftParent ?? STEP_ROOT_ID, DRAFT_ID));
    return out;
  }, [steps, selectedId, hasDraft, draftParent]);

  const runSimple = useCallback(
    (fn: () => Promise<unknown>, context: string) => {
      if (busy) return;
      setBusy(true);
      fn()
        .then(() => onChanged())
        .catch((err) => reportInvokeError(err, { context, notify: true }))
        .finally(() => setBusy(false));
    },
    [busy, onChanged],
  );

  const startAddChild = useCallback(() => {
    if (busy || hasDraft) return;
    const parentId = selectedStep ? selectedStep.id : null;
    setDraftParent(parentId);
    setEditingId(DRAFT_ID);
  }, [busy, hasDraft, selectedStep]);

  const startAddSibling = useCallback(() => {
    if (busy || hasDraft) return;
    setDraftParent(selectedStep ? selectedStep.parentId : null);
    setEditingId(DRAFT_ID);
  }, [busy, hasDraft, selectedStep]);

  const startEdit = useCallback(() => {
    if (busy || hasDraft || !selectedStep) return;
    setEditingId(selectedStep.id);
  }, [busy, hasDraft, selectedStep]);

  const startDelete = useCallback(() => {
    if (busy || hasDraft || !selectedStep) return;
    setDeleting(selectedStep);
  }, [busy, hasDraft, selectedStep]);

  const autoArrange = () => {
    if (busy) return;
    setPosOverrides({});
    setBusy(true);
    tasksApi
      .resetStepPositions(taskId)
      .then(() => {
        onChanged();
        scheduleFitView(fitView, { duration: 300, delayMs: 120 });
      })
      .catch((err) => reportInvokeError(err, { context: "tasks.resetStepPositions", notify: true }))
      .finally(() => setBusy(false));
  };

  const switchDirection = (next: TreeLayoutDir) => {
    if (next === dir || busy) return;
    setDir(next);
    setPosOverrides({});
    setBusy(true);
    tasksApi
      .resetStepPositions(taskId)
      .then(() => {
        onChanged();
        scheduleFitView(fitView, { duration: 300, delayMs: 120 });
      })
      .catch((err) => reportInvokeError(err, { context: "tasks.resetStepPositions", notify: true }))
      .finally(() => setBusy(false));
  };

  const onNodesChange = useCallback((changes: NodeChangeset<FlowNode>) => {
    setNodes((cur) => changes.applyTo(cur));
  }, []);

  const onPaneDoubleClick = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    if (!target.classList.contains("react-flow__pane")) return;
    startAddChild();
    setDraftParent(null);
  };

  const toolBtn =
    "flex h-7 items-center gap-1 rounded-ctl px-2 text-micro text-slate-300 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-35";

  return (
    <section className="rounded-card border border-white/10 bg-white/[0.02] p-4">
      <div className="mb-2.5 flex flex-wrap items-center gap-2">
        <span className="flex h-7 w-7 items-center justify-center rounded-ctl bg-[var(--module-accent-soft)] text-[var(--module-accent)]">
          <Workflow className="h-4 w-4" />
        </span>
        <h3 className="text-body font-semibold text-slate-100">{t("taskPlan.stepsTitle")}</h3>
        <span className="rounded-full bg-white/10 px-2 py-0.5 text-micro tabular-nums text-slate-300">
          {steps.length}
        </span>

        <div className="ml-auto flex flex-wrap items-center gap-1">
          <button type="button" disabled={busy || hasDraft} onClick={startAddChild} className={toolBtn} title="Tab">
            <CornerDownRight className="h-3 w-3" />
            + {t("taskPlan.stepAddChild")}
          </button>
          <button
            type="button"
            disabled={busy || hasDraft || !selectedStep}
            onClick={startAddSibling}
            className={toolBtn}
            title="Enter"
          >
            <GitBranchPlus className="h-3 w-3" />
            + {t("taskPlan.stepAddSibling")}
          </button>
          <button type="button" disabled={busy || hasDraft || !selectedStep} onClick={startEdit} className={toolBtn} title="F2">
            <Pencil className="h-3 w-3" />
            {t("taskPlan.stepEdit")}
          </button>
          <button
            type="button"
            disabled={busy || hasDraft || !selectedStep}
            onClick={startDelete}
            className={`${toolBtn} hover:text-rose-300`}
            title="Delete"
          >
            <Trash2 className="h-3 w-3" />
            {t("taskPlan.stepRemove")}
          </button>
        </div>
      </div>

      <div
        tabIndex={0}
        onKeyDown={(e) => {
          const tag = (e.target as HTMLElement).tagName;
          if (tag === "INPUT" || tag === "TEXTAREA") return;
          if (e.key === "Tab") {
            e.preventDefault();
            startAddChild();
          } else if (e.key === "Enter") {
            e.preventDefault();
            startAddSibling();
          } else if (e.key === "F2") {
            e.preventDefault();
            startEdit();
          } else if (e.key === "Delete" || e.key === "Backspace") {
            e.preventDefault();
            startDelete();
          }
        }}
        onDoubleClick={onPaneDoubleClick}
        className="relative h-[360px] w-full overflow-hidden rounded-xl border border-white/10 bg-[var(--color-surface-deep)] outline-none focus-within:border-[var(--module-accent)]/40"
      >
        <div className="absolute left-2.5 top-2.5 z-10 flex items-center gap-1 rounded-lg border border-white/10 bg-slate-950/80 p-1 backdrop-blur">
          <button
            type="button"
            disabled={busy}
            onClick={autoArrange}
            className="flex h-6 items-center gap-1 rounded px-1.5 text-micro text-slate-300 hover:bg-white/10"
          >
            <ListTree className="h-3 w-3" />
            {t("taskPlan.stepAutoLayout")}
          </button>
          <button
            type="button"
            onClick={() => {
              scheduleFitView(fitView, { duration: 300 });
            }}
            className="flex h-6 items-center gap-1 rounded px-1.5 text-micro text-slate-300 hover:bg-white/10"
          >
            <Maximize2 className="h-3 w-3" />
            {t("taskPlan.stepFitView")}
          </button>
          <button
            type="button"
            onClick={() => switchDirection(dir === "lr" ? "tb" : "lr")}
            title={dir === "lr" ? t("taskPlan.stepDirTb") : t("taskPlan.stepDirLr")}
            className="flex h-6 w-6 items-center justify-center rounded text-slate-300 hover:bg-white/10"
          >
            {dir === "lr" ? <MoveVertical className="h-3 w-3" /> : <MoveHorizontal className="h-3 w-3" />}
          </button>
        </div>

        <ReactFlow<FlowNode, Edge>
          nodes={nodes}
          edges={edges}
          nodeTypes={stepNodeTypes}
          onNodesChange={onNodesChange}
          onNodeClick={(_e, node) => setSelectedId(node.id)}
          onNodeDoubleClick={(e, node) => {
            e.stopPropagation();
            setSelectedId(node.id);
            if (node.id !== STEP_ROOT_ID && node.id !== DRAFT_ID) setEditingId(node.id);
          }}
          onNodeDragStop={(_e, node) => {
            if (node.id === STEP_ROOT_ID || node.id === DRAFT_ID) return;
            setPosOverrides((prev) => ({ ...prev, [node.id]: node.position }));
            tasksApi.setStepPos(node.id, node.position.x, node.position.y).catch((err) =>
              reportInvokeError(err, { context: "tasks.setStepPos", notify: true }),
            );
          }}
          onPaneClick={() => setSelectedId(STEP_ROOT_ID)}
          fitView
          fitViewOptions={CANVAS_FIT_VIEW_OPTIONS}
          minZoom={0.25}
          maxZoom={2}
          deleteKeyCode={null}
          nodesDraggable={!hasDraft}
          nodesConnectable={false}
          elementsSelectable
          proOptions={CANVAS_PRO_OPTIONS}
        >
          <CanvasBackground />
          <CanvasControls />
        </ReactFlow>

        {steps.length === 0 && !hasDraft && (
          <div className="pointer-events-none absolute inset-x-0 bottom-3 z-10 flex flex-col items-center gap-2 px-4 text-center">
            <span className="rounded-full bg-slate-950/85 px-3 py-1 text-micro text-slate-400 ring-1 ring-white/10">
              {t("taskPlan.stepEmptyHint")}
            </span>
            {legacyContacts.length > 0 && (
              <div className="pointer-events-auto flex flex-wrap items-center justify-center gap-2 rounded-lg border border-white/10 bg-slate-900/95 px-3 py-2 text-micro text-slate-400 shadow-lg">
                <span>{t("taskPlan.stepLegacyHint")}</span>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => runSimple(() => tasksApi.importContactsToSteps(taskId), "tasks.importSteps")}
                  className="rounded-ctl bg-[var(--module-accent)] px-2 py-1 font-medium text-white disabled:opacity-40"
                >
                  {t("taskPlan.stepImportLegacy", { count: legacyContacts.length })}
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      <ConfirmDialog
        open={!!deleting}
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          const target = deleting;
          setDeleting(null);
          if (!target) return;
          setSelectedId(STEP_ROOT_ID);
          runSimple(() => tasksApi.removeStep(target.id), "tasks.removeStep");
        }}
        title={t("taskPlan.stepDeleteTitle")}
        desc={
          deleting
            ? (() => {
                const count = collectStepSubtreeIds(steps, deleting.id).length - 1;
                return count > 0
                  ? t("taskPlan.stepDeleteTreeDesc", { text: deleting.text, count })
                  : t("taskPlan.stepDeleteLeafDesc", { text: deleting.text });
              })()
            : ""
        }
        confirmText={t("taskPlan.delete")}
        cancelText={t("taskPlan.cancel")}
        danger
      />
    </section>
  );
}
