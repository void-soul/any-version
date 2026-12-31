import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Connection } from "@xyflow/react";
import { DocumentFull, MindmapLink, MindmapNode, mmApi } from "./types";

export interface LinkDraft {
  id: string;
  sourceId: string;
  targetId: string;
  label: string;
  x: number;
  y: number;
  isNew: boolean;
}

/**
 * 自由关系线：关系线模式（进入模式后才能建线，不再用 Shift 拖线）、
 * 点选两节点建线、拖到节点上建线、弹层保存/编辑/删除。
 */
export function useMindmapRelationLinks({
  full,
  links,
  byId,
  setSelectedId,
  onDocumentUpdate,
  onHistoryPush,
  flashCanvas,
  linkAnchorOnScreen,
}: {
  full: DocumentFull;
  links: MindmapLink[];
  byId: Map<string, MindmapNode>;
  setSelectedId: (id: string | null) => void;
  onDocumentUpdate: (d: DocumentFull) => void;
  onHistoryPush: () => void;
  flashCanvas: (message: string) => void;
  linkAnchorOnScreen: (sourceId: string, targetId: string) => { x: number; y: number };
}) {
  const { t } = useTranslation();
  // 关系线模式：此模式下才能拖/点选建关系线，不改父子关系
  const [linkMode, setLinkMode] = useState(false);
  const [linkFrom, setLinkFrom] = useState<string | null>(null);
  const [linkDraft, setLinkDraft] = useState<LinkDraft | null>(null);
  // 节点 data 里的回调会被 React Flow 缓存，不能闭包捕获会变的状态 → 用 ref 镜像
  const linkFromRef = useRef<string | null>(null);
  const linkModeRef = useRef(false);
  useEffect(() => { linkFromRef.current = linkFrom; }, [linkFrom]);
  useEffect(() => { linkModeRef.current = linkMode; }, [linkMode]);
  // 本次拖线的起点节点 / onConnect 是否已受理（onConnectEnd 兜底用）
  const connectStartRef = useRef<string | null>(null);
  const connectHandledRef = useRef(false);

  // 切换文档时丢弃「关系线起点」的待完成状态
  useEffect(() => { setLinkFrom(null); }, [full.document.id]);

  /** 打开「新建关系线」弹层；同向关系线已存在时直接打开它编辑（不重复建线）。 */
  const openLinkCreator = useCallback((sourceId: string, targetId: string) => {
    const existing = links.find(l => l.sourceId === sourceId && l.targetId === targetId);
    const p = linkAnchorOnScreen(sourceId, targetId);
    if (existing) { setLinkDraft({ id: existing.id, sourceId, targetId, label: existing.label, x: p.x, y: p.y, isNew: false }); return; }
    setLinkDraft({ id: `lk${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, sourceId, targetId, label: "", x: p.x, y: p.y, isNew: true });
  }, [links, linkAnchorOnScreen]);

  /** 点击关系线标签 → 就地编辑（弹层贴着鼠标位置）。 */
  const openLinkEditor = useCallback((link: MindmapLink, e: React.MouseEvent) => {
    setLinkDraft({ id: link.id, sourceId: link.sourceId, targetId: link.targetId, label: link.label, x: e.clientX, y: e.clientY, isNew: false });
  }, []);

  /** 点选节点：关系线模式下退化为「点起点 → 点终点」的点击式连线（不必去够连接点）。
   *  注意：本函数会存进节点 data 被 React Flow 缓存，因此只读 ref，不闭包捕获 linkMode/linkFrom。 */
  const selectNode = useCallback((id: string, e?: React.MouseEvent) => {
    // Ctrl/Cmd 点选是多选切换，交给 React Flow 的 select 变更维护，这里不改成单选
    if (!(e?.ctrlKey || e?.metaKey)) setSelectedId(id);
    if (!linkModeRef.current) return;
    const from = linkFromRef.current;
    if (!from) { setLinkFrom(id); flashCanvas(t("mindmap.linkPickFrom", { name: byId.get(id)?.name ?? id })); return; }
    if (from === id) { setLinkFrom(null); return; } // 再点起点＝取消
    setLinkFrom(null);
    openLinkCreator(from, id);
  }, [setSelectedId, byId, openLinkCreator, flashCanvas, t]);

  /** 保存关系线（新建或改文字）。 */
  const saveLinkDraft = useCallback(() => {
    if (!linkDraft) return;
    const now = new Date().toISOString();
    const old = links.find(l => l.id === linkDraft.id);
    const link: MindmapLink = {
      id: linkDraft.id, documentId: full.document.id, sourceId: linkDraft.sourceId, targetId: linkDraft.targetId,
      label: linkDraft.label.trim(), createdAt: old?.createdAt ?? now, updatedAt: now,
    };
    onHistoryPush();
    void mmApi.upsertLink({ documentId: full.document.id, link });
    const next = old ? links.map(l => (l.id === link.id ? link : l)) : [...links, link];
    onDocumentUpdate({ ...full, links: next });
    setLinkDraft(null);
    flashCanvas(t("mindmap.linkSaved", { label: link.label || t("mindmap.linkMode") }));
  }, [linkDraft, links, full, onDocumentUpdate, onHistoryPush, flashCanvas, t]);

  /** 删除关系线。 */
  const removeLink = useCallback((linkId: string) => {
    onHistoryPush();
    void mmApi.deleteLink({ documentId: full.document.id, linkId });
    onDocumentUpdate({ ...full, links: links.filter(l => l.id !== linkId) });
    setLinkDraft(prev => (prev?.id === linkId ? null : prev));
  }, [links, full, onDocumentUpdate, onHistoryPush]);

  const onConnect = useCallback((connection: Connection) => {
    // 只要连接点之间连上了（哪怕后面被防环等规则拒绝），就不该再走 onConnectEnd 的兜底
    connectHandledRef.current = true;
    const source = connection.source;
    const target = connection.target;
    if (!source || !target || source === target || !byId.has(source) || !byId.has(target)) return;
    // 关系线模式：只加一条带文字的额外关系线，不改父子关系。
    if (linkMode) { openLinkCreator(source, target); return; }
    // 不能连到自己的后代，否则成环。
    let cursor: string | null = source;
    const seen = new Set<string>();
    while (cursor && !seen.has(cursor)) {
      if (cursor === target) return;
      seen.add(cursor);
      cursor = byId.get(cursor)?.parentId ?? null;
    }
    const child = byId.get(target)!;
    onHistoryPush();
    // 目标已有上级 → 改挂到新上级（其子树一并跟随）；没有上级 → 设置上级。
    const updated = { ...child, parentId: source, kind: child.kind === "root" ? "other" : child.kind };
    void mmApi.upsertNode({ documentId: full.document.id, node: updated });
    onDocumentUpdate({ ...full, nodes: full.nodes.map(n => n.id === target ? updated : n) });
    if (child.parentId && child.parentId !== source) {
      flashCanvas(t("mindmap.reparented", { name: child.name, parent: byId.get(source)?.name ?? source }));
    }
  }, [byId, full, onDocumentUpdate, onHistoryPush, linkMode, openLinkCreator, flashCanvas, t]);

  /** 记录拖线起点（松手时 onConnect / onConnectEnd 据此分流）。 */
  const onConnectStart = useCallback((_event: MouseEvent | TouchEvent, params: { nodeId?: string | null }) => {
    connectStartRef.current = params?.nodeId ?? null;
    connectHandledRef.current = false;
  }, []);

  /** 拖线兜底：关系线模式下可以「拖到目标节点的任意位置」松手（不必精确命中 12px 的连接点）。
   *  语义＝从起点节点连到落点节点；只有连接点之间没连上（onConnect 未触发）时才生效。 */
  const onConnectEnd = useCallback((event: MouseEvent | TouchEvent) => {
    const fromId = connectStartRef.current;
    const handled = connectHandledRef.current;
    connectStartRef.current = null;
    connectHandledRef.current = false;
    if (handled || !fromId) return;
    if (!linkMode) return;
    const point = "changedTouches" in event ? event.changedTouches[0] : event;
    if (!point) return;
    const el = document.elementFromPoint(point.clientX, point.clientY);
    const toId = el?.closest(".react-flow__node")?.getAttribute("data-id") ?? null;
    if (!toId || toId === fromId || !byId.has(toId)) return;
    openLinkCreator(fromId, toId);
  }, [linkMode, byId, openLinkCreator]);

  return {
    linkMode,
    setLinkMode,
    linkFrom,
    setLinkFrom,
    linkDraft,
    setLinkDraft,
    openLinkCreator,
    openLinkEditor,
    saveLinkDraft,
    removeLink,
    selectNode,
    onConnect,
    onConnectStart,
    onConnectEnd,
  };
}
