import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [react(), tailwindcss()],

  build: {
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("./index.html", import.meta.url)),
        screenshot: fileURLToPath(new URL("./screenshot.html", import.meta.url)),
        desktop: fileURLToPath(new URL("./desktop.html", import.meta.url)),
      },
    },
  },

  resolve: {
    alias: {
      // 把所有 `import { invoke } from "@tauri-apps/api/core"` 路由到本地包装
      // （在英文界面下翻译后端中文错误消息）。Tauri v2 冻结了
      // __TAURI_INTERNALS__.invoke，不能在运行时替换，只能在模块层拦截。
      "@tauri-apps/api/core": fileURLToPath(new URL("./src/tauriCore.ts", import.meta.url)),
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 8888,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
        protocol: "ws",
        host,
        port: 1421,
      }
      : undefined,
    watch: {
      // Skills are mounted junctions, not frontend sources; their dependencies can form cycles.
      followSymlinks: false,
      ignored: [
        "**/src-tauri/**",
        "**/.agents/**", "**/.codebuddy/**", "**/.claude/**",
        "**/.workbuddy/**", "**/.openclaw/**",
      ],
    },
  },
}));
