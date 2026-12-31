import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

const TREE_KEY = "kira.mindmap.edges.tree";
const REL_KEY = "kira.mindmap.edges.relation";

function readFlag(key: string): boolean {
  try {
    return localStorage.getItem(key) !== "0";
  } catch {
    return true;
  }
}

function writeFlag(key: string, value: boolean) {
  try {
    localStorage.setItem(key, value ? "1" : "0");
  } catch {
    /* localStorage 不可用时仅本次会话生效 */
  }
}

/** 层级线（父子树连线）与关系线的显示/隐藏（快捷键 L / R），持久化到 localStorage。 */
export function useMindmapEdgeVisibility(notify: (message: string) => void) {
  const { t } = useTranslation();
  const [showTreeEdges, setShowTreeEdges] = useState(() => readFlag(TREE_KEY));
  const [showRelEdges, setShowRelEdges] = useState(() => readFlag(REL_KEY));

  const toggleTreeEdges = useCallback(() => {
    const next = !showTreeEdges;
    setShowTreeEdges(next);
    writeFlag(TREE_KEY, next);
    notify(t(next ? "mindmap.treeEdgesShown" : "mindmap.treeEdgesHidden"));
  }, [showTreeEdges, notify, t]);

  const toggleRelEdges = useCallback(() => {
    const next = !showRelEdges;
    setShowRelEdges(next);
    writeFlag(REL_KEY, next);
    notify(t(next ? "mindmap.relEdgesShown" : "mindmap.relEdgesHidden"));
  }, [showRelEdges, notify, t]);

  return { showTreeEdges, showRelEdges, toggleTreeEdges, toggleRelEdges };
}
