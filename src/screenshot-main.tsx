import React from "react";
import ReactDOM from "react-dom/client";
import "./App.css";
import { preapplyThemeAccent } from "./utils/brand";
import { initI18n, loadAppLanguage } from "./i18n/index";
import LongShotBar from "./components/screenshot/LongShotBar";
import ScreenshotOverlay from "./components/screenshot/ScreenshotOverlay";

// 截图浮层独立入口：不加载 App、Monaco 等主界面依赖，避免每次截图都等整包加载。
preapplyThemeAccent();

async function boot() {
  const lang = await loadAppLanguage();
  await initI18n(lang);
  const popup = new URLSearchParams(window.location.search).get("popup");
  const Root = popup === "screenshot-longshot" ? LongShotBar : ScreenshotOverlay;
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <Root />
    </React.StrictMode>,
  );
}

void boot();
