import React from "react";
import ReactDOM from "react-dom/client";
import "./App.css";
import { preapplyThemeAccent } from "./utils/brand";
import { initI18n, loadAppLanguage } from "./i18n/index";
import { installContextMenu } from "./components/shared/contextMenu";
import DesktopWidgetApp from "./components/desktop/DesktopWidgetApp";

// 桌面组件独立入口：只加载 i18n、基础样式与桌面组件代码，避免拖慢组件窗口创建。
preapplyThemeAccent();
installContextMenu();

async function boot() {
  const lang = await loadAppLanguage();
  await initI18n(lang);
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <DesktopWidgetApp />
    </React.StrictMode>,
  );
}

void boot();
