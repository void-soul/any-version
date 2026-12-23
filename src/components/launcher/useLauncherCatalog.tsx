import { useState, useEffect, useMemo, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { reportInvokeError } from "../../utils/invokeOrReport";
import { Classification, Item, LauncherSetting } from "./types";
import type { Dispatch, SetStateAction, RefObject } from "react";

/** Owns the LauncherCatalog feature, independently of page rendering. */
export function useLauncherCatalog({ collapseInitRef, setCollapsedGroups }: {
  collapseInitRef: RefObject<boolean>;
  setCollapsedGroups: Dispatch<SetStateAction<Set<number>>>;
}) {
  const { t } = useTranslation();

  const [classifications, setClassifications] = useState<Classification[]>([]);

  const [activeParentId, setActiveParentId] = useState<number | null>(null);

  const [allItems, setAllItems] = useState<Item[]>([]);

  // 拖拽落地时要用「最新一次 applyMoveLocal 之后」的完整列表计算序号，
  // 渲染闭包可能不是最新的，这里维护一份随渲染同步的引用。
  const allItemsRef = useRef<Item[]>([]);

  useEffect(() => {
    allItemsRef.current = allItems;
  }, [allItems]);


  // Settings
  const [settings, setSettings] = useState<LauncherSetting>({
    moduleHotkeys: { launcher: "Alt+Space" },
    itemIconSize: 32,
    itemColumnNumber: 0,
    cardDensity: "cozy",
    showItemName: true,
    iconBackgroundColor: false,
    itemFontSize: 12,
    itemRadius: 12,
    itemBorder: true,
    categoryFontSize: 12,
    categoryGap: 24,
  });


  // Top-level categories (left sidebar) —— 必须先于 topCategoryIdsRef 的 useEffect（避免 TDZ）
  const topCategories = useMemo(() => {
    return classifications.filter((c) => !c.parentId);
  }, [classifications]);


  // 只认最后一次加载：启动、保存、导入都会触发重载，慢的旧响应不能盖掉新数据
  const loadSeqRef = useRef(0);

  // Load Data
  const loadData = async () => {
    const seq = ++loadSeqRef.current;
    // 设置单独兜底：读取设置失败时用默认外观，不能连累项目列表也显示不出来
    const settingsRequest = invoke<LauncherSetting>("launcher_get_settings").catch((e) => {
      reportInvokeError(e, "launcher.loadSettings");
      return null;
    });
    try {
      const [clsList, items, loadedSettings] = await Promise.all([
        invoke<Classification[]>("launcher_get_classifications"),
        invoke<Item[]>("launcher_get_all_items"),
        settingsRequest,
      ]);
      if (seq !== loadSeqRef.current) return;
      setClassifications(clsList);
      setAllItems(items);
      if (loadedSettings) setSettings(loadedSettings);

      // 首次加载：按各分类「默认收缩全部子分组」设置初始化折叠状态
      if (!collapseInitRef.current && clsList.length > 0) {
        const collapsedParents = new Set(clsList.filter((c) => c.data?.defaultCollapsed).map((c) => c.id));
        const defaults = clsList.filter((c) => c.parentId != null && collapsedParents.has(c.parentId));
        if (defaults.length > 0) setCollapsedGroups(new Set(defaults.map((c) => c.id)));
        collapseInitRef.current = true;
      }

      // 当前分类仍存在就保持不动，否则回到第一个顶级分类。
      // 必须用函数式更新：加载期间用户可能已切换分类，闭包里的旧值会把界面跳回去。
      if (clsList.length > 0) {
        setActiveParentId((prev) =>
          prev !== null && clsList.some((c) => c.id === prev) ? prev : clsList[0].id,
        );
      }
    } catch (e) {
      if (seq !== loadSeqRef.current) return;
      reportInvokeError(e, {
        context: "launcher.loadData",
        notify: true,
        message: t("launcher.loadFail", { err: String(e) }),
      });
    }
  };


  useEffect(() => {
    loadData();
  }, []);
  return {
    classifications,
    activeParentId,
    setActiveParentId,
    allItems,
    setAllItems,
    allItemsRef,
    settings,
    setSettings,
    topCategories,
    loadData,
  };
}
