// 全局右键菜单：禁用 WebView2 自带菜单，换成与当前模块相关的操作 + 开发者工具。
// 每个窗口入口调用一次 installContextMenu()，无需 Provider。
//
// 模块自己处理了右键（preventDefault）时不介入；想在统一菜单里追加条目用
// useContextMenuEntries，想整个替换用 showContextMenu。
import { useEffect, useRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import i18n from "../../../i18n/index";
import { ContextMenuView } from "./ContextMenuView";
import { openDevtools } from "./devtools";
import { dedupeSections, pageActionSections } from "./pageActions";
import { textSections } from "./textActions";
import type { ContextSection } from "./types";

export { DevtoolsMenuItem, openDevtools } from "./devtools";
export type { ContextEntry, ContextSection } from "./types";

type SectionProvider = () => ContextSection;

const providers = new Set<SectionProvider>();
let root: Root | undefined;
let opened = false;
let sequence = 0;

export const isContextMenuOpen = () => opened;

export function closeContextMenu() {
  if (!opened) return;
  opened = false;
  root?.render(null);
}

/** 在指定位置打开菜单；所有菜单末尾统一带「开发者工具」。 */
export function showContextMenu(at: { clientX: number; clientY: number }, sections: ContextSection[]) {
  if (!root) {
    const host = document.createElement("div");
    host.id = "global-context-menu-root";
    host.setAttribute("data-ctx-ignore", "");
    document.body.appendChild(host);
    root = createRoot(host);
  }
  opened = true;
  sequence += 1;
  root.render(
    <ContextMenuView
      key={sequence}
      x={at.clientX}
      y={at.clientY}
      sections={dedupeSections([
        ...sections,
        [{ label: i18n.t("contextMenu.devtools"), hint: "F12", run: openDevtools }],
      ])}
      onClose={closeContextMenu}
    />,
  );
}

/** 组件可见期间，把条目追加到统一右键菜单（模块切走时随 Activity 自动移除）。 */
export function useContextMenuEntries(provider: SectionProvider) {
  const latest = useRef(provider);
  latest.current = provider;
  useEffect(() => {
    const entry: SectionProvider = () => latest.current();
    providers.add(entry);
    return () => {
      providers.delete(entry);
    };
  }, []);
}

/**
 * 安装到当前窗口。`menu: false` 只屏蔽自带菜单、不弹出统一菜单
 * （截图选区等把右键用作「取消」的窗口）。
 */
export function installContextMenu({ menu = true }: { menu?: boolean } = {}) {
  window.addEventListener("contextmenu", (event) => {
    if (event.defaultPrevented) {
      closeContextMenu();
      return;
    }
    event.preventDefault();
    const target = event.target;
    if (!menu || !(target instanceof Element) || target.closest('[role="menu"], #global-context-menu-root')) return;
    showContextMenu(event, [
      ...textSections(target),
      ...pageActionSections(target),
      ...[...providers].map((provider) => provider()),
    ]);
  });
  // 服务预览 iframe 跨域，由注入脚本自绘菜单；「开发者工具」请主窗口代为打开
  window.addEventListener("message", (event) => {
    if ((event.data as { type?: unknown } | null)?.type !== "kira:open-devtools") return;
    const fromOwnFrame = [...document.querySelectorAll("iframe")].some(
      (frame) => frame.contentWindow === event.source,
    );
    if (fromOwnFrame) openDevtools();
  });
}
