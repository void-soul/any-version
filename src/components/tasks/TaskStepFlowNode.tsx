import { memo, useEffect, useState } from "react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { CornerDownLeft, ListTree, Workflow } from "lucide-react";

export type StepFlowData = {
  text: string;
  isRoot: boolean;
  editing: boolean;
  selected: boolean;
  targetPosition: Position;
  sourcePosition: Position;
  onCommit: (id: string, text: string) => void;
  onCancelEdit: () => void;
};

export const StepFlowNode = memo(function StepFlowNode({
  id,
  data,
}: NodeProps<Node<StepFlowData>>) {
  const [draft, setDraft] = useState(data.text);
  const [composing, setComposing] = useState(false);

  useEffect(() => {
    if (data.editing) setDraft(data.text === "" ? "" : data.text);
  }, [data.editing, data.text]);

  const commit = () => data.onCommit(id, draft);

  return (
    <div
      className={
        data.isRoot
          ? `flex w-[208px] items-center gap-2 rounded-xl border px-3 py-2.5 shadow-lg transition-all ${
              data.selected
                ? "border-[var(--module-accent)] ring-2 ring-[var(--module-accent)]/30"
                : "border-[var(--module-accent)]/40"
            }`
          : `flex h-[42px] w-[208px] items-center gap-2 rounded-xl border bg-[var(--color-surface-panel)] px-3 shadow-md transition-all ${
              data.selected
                ? "border-[var(--module-accent)] ring-2 ring-[var(--module-accent)]/25"
                : "border-white/15 hover:border-white/30"
            }`
      }
      style={
        data.isRoot
          ? {
              background:
                "linear-gradient(135deg, color-mix(in srgb, var(--module-accent) 32%, transparent), color-mix(in srgb, var(--module-accent) 12%, var(--color-surface-panel)))",
            }
          : undefined
      }
      title={data.editing ? undefined : data.text}
    >
      <Handle
        type="target"
        position={data.targetPosition}
        className="!h-1.5 !w-1.5 !border-0 !bg-transparent !opacity-0"
      />
      {data.isRoot ? (
        <ListTree className="h-3.5 w-3.5 shrink-0 text-[var(--module-accent)]" />
      ) : (
        <Workflow className="h-3 w-3 shrink-0 text-slate-500" />
      )}

      {data.editing ? (
        <input
          value={draft}
          autoFocus
          maxLength={120}
          placeholder="…"
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setDraft(e.target.value)}
          onCompositionStart={() => setComposing(true)}
          onCompositionEnd={() => setComposing(false)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !composing && !e.nativeEvent.isComposing) {
              e.preventDefault();
              commit();
            } else if (e.key === "Escape") {
              e.preventDefault();
              data.onCancelEdit();
            }
          }}
          onBlur={commit}
          onDoubleClick={(e) => e.stopPropagation()}
          className="nodrag nopan h-6 min-w-0 flex-1 rounded border border-white/15 bg-black/30 px-1.5 text-caption text-slate-100 outline-none focus:border-[var(--module-accent)]"
        />
      ) : (
        <span
          className={`min-w-0 flex-1 truncate text-caption font-medium ${
            data.isRoot ? "text-white" : "text-slate-200"
          }`}
        >
          {data.text}
        </span>
      )}

      {!data.editing && data.selected && !data.isRoot && (
        <CornerDownLeft className="h-3 w-3 shrink-0 text-slate-600" />
      )}

      <Handle
        type="source"
        position={data.sourcePosition}
        className="!h-1.5 !w-1.5 !border-0 !bg-transparent !opacity-0"
      />
    </div>
  );
});

export const stepNodeTypes = { taskStep: StepFlowNode };
