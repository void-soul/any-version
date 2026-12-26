// 桌面小组件前端 API 封装与类型（字段与 Rust 侧 camelCase 一一对应）。
import { invoke } from "@tauri-apps/api/core";

export type WidgetKind =
  | "desktop-container"
  | "music"
  | "tasks"
  | "favorites"
  | "buddy-credit"
  | "buddy-2api"
  | "translate"
  | "picky"
  | "mihomo"
  | "clipboard"
  | "otp"
  | "screenshot"
  | "launcher"
  | "rdp"
  | "cert"
  | "network"
  | "http-server"
  | "rtsp-server"
  | "service"
  | "api-history"
  | "ai-usage"
  | "news";

export interface DesktopWidget {
  id: string;
  kind: WidgetKind;
  x: number;
  y: number;
  width: number;
  height: number;
  visible: boolean;
  locked: boolean;
  config: Record<string, unknown>;
  /** 相对工作区可放置行程的锚点（0..1），分辨率/DPI 变化时由后端按锚点重算位置 */
  anchorX?: number | null;
  anchorY?: number | null;
}

export interface ScreenBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DesktopLayout {
  version: number;
  /** 桌面组件功能总开关：关闭后关闭全部组件窗口并恢复系统原生桌面内容 */
  enabled: boolean;
  /** 组件与系统原生桌面图标同时显示；关闭时有组件就只显示组件 */
  showNativeIcons: boolean;
  widgets: DesktopWidget[];
  workArea?: ScreenBounds | null;
  scaleFactor?: number;
}

export interface DesktopItem {
  path: string;
  name: string;
  /** folder | shortcut | file */
  kind: string;
  /** user | public */
  source: string;
  modifiedMs: number;
  size: number;
}

export interface ItemIcon {
  path: string;
  icon: string | null;
}

export const LAYOUT_UPDATED_EVENT = "desktop-layout-updated";
/** 组件窗口创建失败明细（部分失败时广播，已打开的组件照常保留）。 */
export const DESKTOP_WIDGET_ERRORS_EVENT = "desktop-widget-errors";
/** 双击桌面空白把全部组件隐藏时广播（用于提示恢复入口）。 */
export const DESKTOP_WIDGETS_HIDDEN_EVENT = "desktop-widgets-hidden";

export interface DesktopWidgetErrors {
  count: number;
  errors: string[];
}

export interface WidgetProps {
  widget: DesktopWidget;
  layout: DesktopLayout;
}

export const desktopApi = {
  getLayout: () => invoke<DesktopLayout>("desktop_get_layout"),
  getScreenBounds: () => invoke<ScreenBounds>("desktop_get_screen_bounds"),
  addWidget: (kind: WidgetKind) => invoke<DesktopLayout>("desktop_add_widget", { kind }),
  removeWidget: (id: string) => invoke<DesktopLayout>("desktop_remove_widget", { id }),
  updateWidgetRect: (id: string, x: number, y: number, width: number, height: number) =>
    invoke<DesktopLayout>("desktop_update_widget_rect", { id, x, y, width, height }),
  previewWidgetRect: (
    id: string,
    kind: WidgetKind,
    x: number,
    y: number,
    width: number,
    height: number,
  ) => invoke<void>("desktop_preview_widget_rect", { id, kind, x, y, width, height }),
  updateWidgetConfig: (id: string, config: Record<string, unknown>) =>
    invoke<DesktopLayout>("desktop_update_widget_config", { id, config }),
  setWidgetVisible: (id: string, visible: boolean) =>
    invoke<DesktopLayout>("desktop_set_widget_visible", { id, visible }),
  setWidgetLocked: (id: string, locked: boolean) =>
    invoke<DesktopLayout>("desktop_set_widget_locked", { id, locked }),
  setAllVisible: (visible: boolean) =>
    invoke<DesktopLayout>("desktop_set_all_visible", { visible }),
  restoreWidgets: () => invoke<DesktopLayout>("desktop_restore_widgets"),
  listItems: () => invoke<DesktopItem[]>("desktop_list_items"),
  getItemIcons: (paths: string[]) =>
    invoke<ItemIcon[]>("desktop_get_item_icons", { paths }),
  openItem: (path: string) => invoke<void>("desktop_open_item", { path }),
  revealItem: (path: string) => invoke<void>("desktop_reveal_item", { path }),
  openDesktopDir: () => invoke<void>("desktop_open_desktop_dir"),
  setFeatureEnabled: (enabled: boolean) =>
    invoke<DesktopLayout>("desktop_set_feature_enabled", { enabled }),
  setShowNativeIcons: (show: boolean) =>
    invoke<DesktopLayout>("desktop_set_show_native_icons", { show }),
  openModule: (moduleId: string) => invoke<void>("desktop_open_module", { moduleId }),
};
