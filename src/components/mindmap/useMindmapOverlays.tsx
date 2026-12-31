import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { DocumentFull, MindmapBoundary, MindmapNode, MindmapSummary, mmApi } from "./types";
import { commonParentOf } from "./overlayGeometry";

export interface OverlayDraft {
  kind: "summary" | "boundary";
  id: string;
  nodeIds: string[];
  parentId: string | null;
  label: string;
  x: number;
  y: number;
  isNew: boolean;
}

/**
 * 概要 / 外框标注的增删改：框选多选后创建（弹层输入标签）或点标签编辑。
 * 状态落在 full.summaries / full.boundaries 上，持久化走 mm_upsert_* / mm_delete_*。
 */
export function useMindmapOverlays({
  full,
  byId,
  selectedIds,
  onDocumentUpdate,
  onHistoryPush,
  flashCanvas,
}: {
  full: DocumentFull;
  byId: Map<string, MindmapNode>;
  selectedIds: string[];
  onDocumentUpdate: (d: DocumentFull) => void;
  onHistoryPush: () => void;
  flashCanvas: (message: string) => void;
}) {
  const { t } = useTranslation();
  const [overlayDraft, setOverlayDraft] = useState<OverlayDraft | null>(null);
  const summaries = full.summaries ?? [];
  const boundaries = full.boundaries ?? [];

  /** 框选后点工具条按钮：打开新建弹层（概要要求全部同级同父级）。 */
  const openCreate = useCallback((kind: "summary" | "boundary", anchor: { clientX: number; clientY: number }) => {
    const ids = selectedIds.filter(id => byId.has(id));
    if (ids.length === 0) return;
    if (kind === "summary") {
      const cp = commonParentOf(ids, byId);
      if (!cp.ok) { flashCanvas(t("mindmap.summarySameParent")); return; }
      setOverlayDraft({
        kind, id: `sm${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        nodeIds: ids, parentId: cp.parentId, label: t("mindmap.summaryDefaultLabel"),
        x: anchor.clientX, y: anchor.clientY, isNew: true,
      });
      return;
    }
    setOverlayDraft({
      kind, id: `bd${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      nodeIds: ids, parentId: null, label: t("mindmap.boundaryDefaultLabel"),
      x: anchor.clientX, y: anchor.clientY, isNew: true,
    });
  }, [selectedIds, byId, flashCanvas, t]);

  /** 点概要/外框标签：打开编辑弹层。 */
  const openEditor = useCallback((kind: "summary" | "boundary", item: MindmapSummary | MindmapBoundary, e: React.MouseEvent) => {
    setOverlayDraft({
      kind, id: item.id, nodeIds: item.nodeIds,
      parentId: kind === "summary" ? ((item as MindmapSummary).parentId ?? null) : null,
      label: item.label, x: e.clientX, y: e.clientY, isNew: false,
    });
  }, []);

  const saveDraft = useCallback(() => {
    if (!overlayDraft) return;
    const now = new Date().toISOString();
    const label = overlayDraft.label.trim();
    if (overlayDraft.kind === "summary") {
      const old = summaries.find(s => s.id === overlayDraft.id);
      const rec: MindmapSummary = {
        id: overlayDraft.id, documentId: full.document.id, parentId: overlayDraft.parentId,
        nodeIds: overlayDraft.nodeIds, label, color: old?.color ?? "#34d399",
        createdAt: old?.createdAt ?? now, updatedAt: now,
      };
      onHistoryPush();
      void mmApi.upsertSummary({ documentId: full.document.id, summary: rec });
      onDocumentUpdate({ ...full, summaries: old ? summaries.map(s => s.id === rec.id ? rec : s) : [...summaries, rec] });
      flashCanvas(t(old ? "mindmap.overlaySaved" : "mindmap.summarySaved"));
    } else {
      const old = boundaries.find(b => b.id === overlayDraft.id);
      const rec: MindmapBoundary = {
        id: overlayDraft.id, documentId: full.document.id, nodeIds: overlayDraft.nodeIds,
        label, color: old?.color ?? "#34d399", createdAt: old?.createdAt ?? now, updatedAt: now,
      };
      onHistoryPush();
      void mmApi.upsertBoundary({ documentId: full.document.id, boundary: rec });
      onDocumentUpdate({ ...full, boundaries: old ? boundaries.map(b => b.id === rec.id ? rec : b) : [...boundaries, rec] });
      flashCanvas(t(old ? "mindmap.overlaySaved" : "mindmap.boundarySaved"));
    }
    setOverlayDraft(null);
  }, [overlayDraft, summaries, boundaries, full, onDocumentUpdate, onHistoryPush, flashCanvas, t]);

  const removeOverlay = useCallback((kind: "summary" | "boundary", id: string) => {
    onHistoryPush();
    if (kind === "summary") {
      void mmApi.deleteSummary({ documentId: full.document.id, summaryId: id });
      onDocumentUpdate({ ...full, summaries: summaries.filter(s => s.id !== id) });
    } else {
      void mmApi.deleteBoundary({ documentId: full.document.id, boundaryId: id });
      onDocumentUpdate({ ...full, boundaries: boundaries.filter(b => b.id !== id) });
    }
    setOverlayDraft(prev => (prev?.id === id ? null : prev));
  }, [summaries, boundaries, full, onDocumentUpdate, onHistoryPush]);

  /** 删除节点后：草稿引用了已删节点就关掉弹层。 */
  const pruneDraft = useCallback((removed: Set<string>) => {
    setOverlayDraft(prev => (prev && prev.nodeIds.some(id => removed.has(id)) ? null : prev));
  }, []);

  return { overlayDraft, setOverlayDraft, openCreate, openEditor, saveDraft, removeOverlay, pruneDraft };
}
