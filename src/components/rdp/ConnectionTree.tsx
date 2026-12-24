import { useRef, useState, type ReactNode } from "react";
import { DndContext, DragOverlay, KeyboardSensor, PointerSensor, closestCorners, pointerWithin, useDraggable, useDroppable, useSensor, useSensors, type CollisionDetection, type DragEndEvent, type DragStartEvent } from "@dnd-kit/core";
import { sortableKeyboardCoordinates } from "@dnd-kit/sortable";
import { ChevronDown, ChevronRight, Folder, FolderOpen, FolderPlus, GripVertical, Pencil, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { buildTree, normalizePath, type FolderNode } from "./groupTree";

/** 树里只需要这些字段；RdpConnection 结构兼容（多余字段忽略）。 */
export interface TreeConn {
  id: string;
  name: string;
  group: string;
  kind: string;
  host: string;
  port: number;
  username: string;
  note?: string;
}

type TreeDragData =
  | { type: "connection"; id: string }
  | { type: "folder"; path: string };

function readDragData(data: unknown): TreeDragData | null {
  if (!data || typeof data !== "object") return null;
  const current = data as { current?: unknown };
  const value = (current.current && typeof current.current === "object" ? current.current : data) as Partial<TreeDragData>;
  if (value.type === "connection" && typeof value.id === "string") return { type: "connection", id: value.id };
  if (value.type === "folder" && typeof value.path === "string") return { type: "folder", path: value.path };
  return null;
}

const FOLDER_DROP_PREFIX = "folder-drop:";

/** 父目录现在会包住子目录；多个命中时取路径最深的一层，避免拖到子目录却落到父目录。 */
export function pickDeepestFolderCollision<T extends { id: string | number }>(collisions: T[]): T | null {
  const folders = collisions.filter((collision) => String(collision.id).startsWith(FOLDER_DROP_PREFIX));
  if (folders.length === 0) return null;
  const depth = (collision: T) =>
    String(collision.id).slice(FOLDER_DROP_PREFIX.length).split("/").filter(Boolean).length;
  return folders.reduce((best, current) => (depth(current) > depth(best) ? current : best));
}

function treeCollisionDetection(args: Parameters<CollisionDetection>[0]) {
  const pointerCollisions = pointerWithin(args);
  const folderCollision = pickDeepestFolderCollision(pointerCollisions);
  if (folderCollision) return [folderCollision];
  if (pointerCollisions.length > 0) return pointerCollisions;
  return closestCorners(args);
}

function DraggableConnectionRow({ conn, depth, renderActions, onActivateConnection, justDraggedAtRef }: {
  conn: TreeConn;
  depth: number;
  renderActions: (conn: TreeConn) => ReactNode;
  onActivateConnection: (id: string) => void;
  justDraggedAtRef: React.RefObject<number>;
}) {
  const { t } = useTranslation();
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `connection:${conn.id}`,
    data: { type: "connection", id: conn.id } satisfies TreeDragData,
  });
  return (
    <div data-ctx-row
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      aria-label={conn.name}
      onDoubleClick={(e) => {
        if (Date.now() - justDraggedAtRef.current < 300) return;
        if ((e.target as HTMLElement).closest("button, input, select, textarea, a")) return;
        onActivateConnection(conn.id);
      }}
      className={`flex touch-none items-center gap-2 border-t border-white/5 py-1.5 pr-2 hover:bg-white/5 ${isDragging ? "opacity-40" : ""}`}
      style={{ paddingLeft: 26 + depth * 14 }}
    >
      <GripVertical className="h-3.5 w-3.5 shrink-0 cursor-grab text-slate-600 active:cursor-grabbing" />
      <span className="w-14 shrink-0 text-micro text-slate-500">
        {conn.kind === "ssh" ? t("rdp.kindSshShort") : t("rdp.kindRdpShort")}
      </span>
      <span className="min-w-0 flex-1 cursor-pointer" title={conn.note || undefined}>
        <span className="block truncate text-caption font-medium text-slate-200">{conn.name}</span>
        <span className="block truncate text-micro text-slate-500">
          {conn.username ? `${conn.username}@` : ""}{conn.host}:{conn.port}
        </span>
      </span>
      <span className="flex shrink-0 gap-1" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        {renderActions(conn)}
      </span>
    </div>
  );
}

function FolderHeader({ node, depth, editing, draft, isCollapsed, onToggle, onDraftChange, onCommitRename, onCancelRename, onStartRename, onDeleteFolder }: {
  node: FolderNode<TreeConn>;
  depth: number;
  editing: boolean;
  draft: string;
  isCollapsed: boolean;
  onToggle: () => void;
  onDraftChange: (value: string) => void;
  onCommitRename: () => void;
  onCancelRename: () => void;
  onStartRename: () => void;
  onDeleteFolder: (path: string) => void;
}) {
  const { t } = useTranslation();
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({
    id: `folder:${node.path}`,
    data: { type: "folder", path: node.path } satisfies TreeDragData,
    disabled: editing,
  });
  return (
    <div
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      aria-label={node.name}
      className={`group flex touch-none items-center gap-1 border-t border-white/5 py-1.5 pr-2 hover:bg-white/5 ${isDragging ? "opacity-40" : ""}`}
      style={{ paddingLeft: 8 + depth * 14 }}
    >
      <button className="p-0.5 text-slate-500 hover:text-slate-200" onPointerDown={(e) => e.stopPropagation()} onClick={onToggle}>
        {isCollapsed ? <ChevronRight className="h-3 w-3" /> : <ChevronDown className="h-3 w-3" />}
      </button>
      {isCollapsed ? <Folder className="h-3.5 w-3.5 text-[var(--module-accent)]/80" /> : <FolderOpen className="h-3.5 w-3.5 text-[var(--module-accent)]/80" />}
      {editing ? (
        <input
          autoFocus
          value={draft}
          onChange={(e) => onDraftChange(e.target.value)}
          onBlur={onCommitRename}
          onKeyDown={(e) => {
            if (e.key === "Enter") onCommitRename();
            if (e.key === "Escape") onCancelRename();
          }}
          className="min-w-0 flex-1 rounded bg-black/40 px-1.5 py-0.5 text-tiny text-slate-100 outline-none ring-1 ring-[var(--module-accent-ring)]"
        />
      ) : (
        <span className="min-w-0 flex-1 truncate text-tiny text-slate-100">{node.name}</span>
      )}
      <span className="text-micro text-slate-500">{node.items.length}</span>
      <span className="flex shrink-0 gap-0.5 opacity-0 transition-opacity group-hover:opacity-100" onPointerDown={(e) => e.stopPropagation()}>
        <button
          className="rounded p-0.5 text-slate-500 hover:text-slate-200"
          title={t("folders.rename")}
          onClick={onStartRename}
        >
          <Pencil className="h-3 w-3" />
        </button>
        <button
          className="rounded p-0.5 text-slate-500 hover:text-rose-300"
          title={t("folders.remove")}
          onClick={() => onDeleteFolder(node.path)}
        >
          <Trash2 className="h-3 w-3" />
        </button>
      </span>
    </div>
  );
}

/** 文件夹整组放置区：高亮覆盖标题行和组内的子目录/连接，与任务计划一致。 */
function DroppableFolderGroup({ path, children }: { path: string; children: ReactNode }) {
  const { setNodeRef, isOver } = useDroppable({
    id: `${FOLDER_DROP_PREFIX}${path}`,
    data: { type: "folder", path } satisfies TreeDragData,
  });
  return (
    <div
      ref={setNodeRef}
      className={`rounded-md border transition-colors ${isOver ? "border-[var(--module-accent)] bg-[var(--module-accent-soft)]" : "border-transparent"}`}
    >
      {children}
    </div>
  );
}

function DroppableRootZone() {
  const { t } = useTranslation();
  const { setNodeRef, isOver } = useDroppable({ id: "tree-root" });
  return (
    <div
      ref={setNodeRef}
      className={`flex items-center justify-center gap-1.5 border-t border-white/5 py-2 text-micro transition-colors ${isOver ? "bg-[var(--module-accent-soft)] text-[var(--module-accent)] ring-1 ring-inset ring-[var(--module-accent-ring)]" : "text-slate-500 hover:bg-white/5"}`}
    >
      <FolderOpen className="h-3.5 w-3.5" />
      {t("folders.rootDropHint")}
    </div>
  );
}

/**
 * 连接列表 = 文件夹树。
 *
 * 分组就是文件夹，连接自身不维护「分组字段」这一层概念：界面上只通过拖拽
 * 改路径（`prod/web` 这种存在 `group` 里）。空文件夹由后端单独存路径清单，
 * 因此这里要同时接收 `folders` 与 `connections`。
 */
export function ConnectionTree({ connections, folders, onMoveConnection, onMoveFolder, onRenameFolder, onDeleteFolder, onCreateFolder, onActivateConnection, renderActions, emptyText }: {
  connections: TreeConn[];
  folders: string[];
  onMoveConnection: (connectionId: string, folder: string) => void;
  /** 把 from 文件夹整体移到 to 下（to 为空 = 移到根） */
  onMoveFolder: (from: string, to: string) => void;
  onRenameFolder: (from: string, to: string) => void;
  onDeleteFolder: (path: string) => void;
  onCreateFolder: (path: string) => void;
  onActivateConnection: (connectionId: string) => void;
  renderActions: (conn: TreeConn) => ReactNode;
  emptyText: string;
}) {
  const { t } = useTranslation();
  const tree = buildTree(connections, folders);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [activeDrag, setActiveDrag] = useState<{ data: TreeDragData; label: string } | null>(null);
  const justDraggedAtRef = useRef(0);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const handleDragStart = (event: DragStartEvent) => {
    const data = readDragData(event.active.data.current);
    if (!data) return;
    const label = data.type === "connection"
      ? connections.find((conn) => conn.id === data.id)?.name ?? data.id
      : data.path.split("/").pop() ?? data.path;
    setActiveDrag({ data, label });
  };

  const finishDrag = () => {
    justDraggedAtRef.current = Date.now();
    setActiveDrag(null);
  };

  const handleDragEnd = (event: DragEndEvent) => {
    finishDrag();
    const data = readDragData(event.active.data.current);
    if (!data || !event.over) return;
    const target = event.over.id === "tree-root"
      ? ""
      : String(event.over.id).startsWith(FOLDER_DROP_PREFIX)
        ? String(event.over.id).slice(FOLDER_DROP_PREFIX.length)
        : null;
    if (target === null) return;
    if (data.type === "connection") {
      onMoveConnection(data.id, target);
      return;
    }
    const from = normalizePath(data.path);
    if (target === from || target.startsWith(`${from}/`)) return;
    const leaf = from.split("/").pop() ?? from;
    const next = target ? `${target}/${leaf}` : leaf;
    if (next !== from) onMoveFolder(from, next);
  };

  const commitCreate = () => {
    const name = newName.trim();
    setCreating(false);
    setNewName("");
    if (name) onCreateFolder(name);
  };

  const commitRename = (from: string) => {
    const value = draft.trim();
    setEditing(null);
    if (value && value !== from) {
      // 只改最后一段，保持它在原来的父级下
      const parent = from.split("/").slice(0, -1).join("/");
      onRenameFolder(from, parent ? `${parent}/${value}` : value);
    }
  };

  const renderConn = (conn: TreeConn, depth: number) => (
    <DraggableConnectionRow
      key={conn.id}
      conn={conn}
      depth={depth}
      renderActions={renderActions}
      onActivateConnection={onActivateConnection}
      justDraggedAtRef={justDraggedAtRef}
    />
  );

  const renderNode = (node: FolderNode<TreeConn>, depth: number): ReactNode => {
    if (node.path === "") {
      return (
        <>
          {creating && (
            <div className="flex items-center gap-1 border-t border-white/5 px-3 py-1.5" style={{ paddingLeft: 12 }}>
              <FolderPlus className="h-3.5 w-3.5 text-[var(--module-accent)]" />
              <input
                autoFocus
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                onBlur={commitCreate}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitCreate();
                  if (e.key === "Escape") { setCreating(false); setNewName(""); }
                }}
                placeholder={t("folders.namePlaceholder")}
                className="min-w-0 flex-1 rounded bg-black/40 px-1.5 py-0.5 text-tiny text-slate-100 outline-none ring-1 ring-[var(--module-accent-ring)]"
              />
            </div>
          )}
          {node.folders.map((child) => renderNode(child, 0))}
          {node.items.map((conn) => renderConn(conn, 0))}
          {node.folders.length === 0 && node.items.length === 0 && !creating && (
            <div className="px-3 py-8 text-center text-slate-500">{emptyText}</div>
          )}
          <DroppableRootZone />
        </>
      );
    }

    const isCollapsed = collapsed[node.path] ?? false;
    return (
      <DroppableFolderGroup key={node.path} path={node.path}>
        <FolderHeader
          node={node}
          depth={depth}
          editing={editing === node.path}
          draft={draft}
          isCollapsed={isCollapsed}
          onToggle={() => setCollapsed((prev) => ({ ...prev, [node.path]: !isCollapsed }))}
          onDraftChange={setDraft}
          onCommitRename={() => commitRename(node.path)}
          onCancelRename={() => setEditing(null)}
          onStartRename={() => { setEditing(node.path); setDraft(node.name); }}
          onDeleteFolder={onDeleteFolder}
        />
        {!isCollapsed && (
          <>
            {node.folders.map((child) => renderNode(child, depth + 1))}
            {node.items.map((conn) => renderConn(conn, depth + 1))}
          </>
        )}
      </DroppableFolderGroup>
    );
  };

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={treeCollisionDetection}
      onDragStart={handleDragStart}
      onDragEnd={handleDragEnd}
      onDragCancel={finishDrag}
    >
      <div className="min-h-0 flex-1 overflow-auto rounded border border-white/10">
        <div className="sticky top-0 z-10 flex items-center gap-2 border-b border-white/10 bg-slate-900/95 px-2 py-1.5">
          <button
            className="flex items-center gap-1 rounded px-1.5 py-0.5 text-tiny text-slate-300 hover:bg-white/10"
            onClick={() => { setCreating(true); setNewName(""); }}
          >
            <FolderPlus className="h-3.5 w-3.5" />
            {t("folders.create")}
          </button>
          <span className="text-micro text-slate-500">{t("folders.hint")}</span>
        </div>
        {renderNode(tree, 0)}
      </div>
      <DragOverlay dropAnimation={null}>
        {activeDrag && (
          <div className="flex max-w-64 items-center gap-2 rounded border border-[var(--module-accent-ring)] bg-slate-800 px-3 py-2 text-tiny text-slate-100 shadow-lg">
            {activeDrag.data.type === "folder" ? <Folder className="h-3.5 w-3.5 text-[var(--module-accent)]" /> : <GripVertical className="h-3.5 w-3.5 text-slate-400" />}
            <span className="truncate">{activeDrag.label}</span>
          </div>
        )}
      </DragOverlay>
    </DndContext>
  );
}
