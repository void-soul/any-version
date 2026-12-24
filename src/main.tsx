import React from "react";
import ReactDOM from "react-dom/client";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { preapplyThemeAccent } from "./utils/brand";
import { installUnhandledInvokeReporter } from "./utils/unhandledInvoke";
import "./App.css";

// 首帧前同步预置主题色：外观配置要走 invoke 异步取，等它回来之前页面会先用默认色画一帧，
// 用户会看到主色「跳变」。这里用本地缓存先把 --module-accent 系列写到 documentElement，
// 后端配置到达后由 App 覆盖。抄自 EchoBird b1b868b3（restore saved palette before first paint）。
preapplyThemeAccent();

// 划词翻译等悬浮窗：独立无边框窗口，以 `index.html?popup=...` 打开，
// 此时只渲染对应的轻量组件，而不挂载整个 App。
// 关键：Monaco 全量 bundle 与 App 只在该分支动态加载，
// 避免每次打开悬浮窗都要等待整包加载（否则首开要 5~6 秒才弹出）。
// 截图浮层使用独立入口 screenshot.html（见 src/screenshot-main.tsx），不经过这里。
// 样式：Tailwind 指令在 App.css 中，入口顶部已统一引入，悬浮窗无需再加载 App.tsx。
const POPUP_KIND = new URLSearchParams(window.location.search).get("popup");

// 禁用 WebView2 自带右键菜单，换成与模块相关的菜单；录屏条 / 选区框太小放不下菜单，只屏蔽。
void import("./components/shared/contextMenu").then(({ installContextMenu }) =>
  installContextMenu({ menu: !POPUP_KIND?.startsWith("screenshot-record") }),
);

if (POPUP_KIND === "translate" || POPUP_KIND === "mindmap-node" || POPUP_KIND === "mindmap-sticker" || POPUP_KIND === "mindmap" || POPUP_KIND === "file-search" || POPUP_KIND === "screenshot-pin" || POPUP_KIND === "screenshot-pin-edit" || POPUP_KIND === "screenshot-recording" || POPUP_KIND === "screenshot-record-frame") {
  const mod = POPUP_KIND === "translate"
    ? import("./components/TranslatePopup")
    : POPUP_KIND === "mindmap-sticker"
    ? import("./components/mindmap/MindmapStickerPopup")
    : POPUP_KIND === "file-search"
    ? import("./components/FileSearchPopup")
    : POPUP_KIND === "screenshot-pin"
    ? import("./components/screenshot/ScreenshotPin")
    : POPUP_KIND === "screenshot-pin-edit"
    ? import("./components/screenshot/PinEditWindow")
    : POPUP_KIND === "screenshot-recording"
    ? import("./components/screenshot/RecordingBar")
    : POPUP_KIND === "screenshot-record-frame"
    ? import("./components/screenshot/RecordFrame")
    : import("./components/mindmap/MindmapNodePopup");
  // 悬浮窗同样需要 i18n：与主应用一致，先读后端语言偏好初始化，
  // 否则 useTranslation 只会返回原始 key。
  import("./i18n/index").then(async ({ loadAppLanguage, initI18n }) => {
    const lang = await loadAppLanguage();
    await initI18n(lang);
    void mod.then(({ default: Popup }) => {
      ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
        <React.StrictMode>
          <Popup />
        </React.StrictMode>,
      );
    });
  });
} else {
  installUnhandledInvokeReporter();
  // 禁止 WebView 默认快捷键：F3（页面搜索）、F5（刷新）。
  // 这些是浏览器内置行为，会误触发页面搜索框或整体刷新（丢失前端状态），
  // 且可能与 Kira 的全局热键冲突，故在应用层统一拦截。
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key === "F3" || e.key === "F5") {
        e.preventDefault();
        e.stopPropagation();
      }
      // 按 ESC 隐藏窗口（贴近系统托盘，不退出进程）。
      // 弹框打开时（存在 .modal-mask 遮罩）不响应，弹框只允许通过关闭按钮关闭。
      if (e.key === "Escape") {
        if (document.querySelector(".modal-mask")) return;
        // 右键菜单打开时 ESC 只关菜单
        if (document.querySelector('#global-context-menu-root [role="menu"]')) return;
        console.log("[main] ESC 按下，尝试隐藏窗口");
        getCurrentWindow()
          .hide()
          .then(() => console.log("[main] 窗口已隐藏"))
          .catch((err) => console.error("[main] 隐藏窗口失败:", err));
      }
    },
    true, // 捕获阶段，确保优先于 WebView 默认处理
  );

  // 主应用：立即渲染，不阻塞首屏。Monaco 改为真正按需加载——
  // 不再在启动路径上 import("./monacoSetup")（那会连带拉取 ~3.5MB monaco 核心），
  // 而是由共享 MonacoEditor 组件在首个编辑器真正挂载时才依次加载
  // monacoSetup（配置本地 worker）→ @monaco-editor/react → monaco 核心。
  // 国际化：先读取后端语言偏好（config.language）初始化 i18n，再挂载 App。
  import("./i18n/index").then(async ({ loadAppLanguage, initI18n }) => {
    const lang = await loadAppLanguage();
    await initI18n(lang);
    import("./App").then(({ default: App }) => {
      ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
        <React.StrictMode>
          <ErrorBoundary>
            <App />
          </ErrorBoundary>
        </React.StrictMode>,
      );
    });
  });
}
