// 桌面小组件静态元数据（纯数据 + 纯函数，便于单测；组件实现映射在 registry.tsx）。
import {
  Activity,
  AppWindow,
  Bookmark,
  Bot,
  Boxes,
  CalendarDays,
  Clipboard,
  Coins,
  FlaskConical,
  KeyRound,
  Languages,
  LayoutGrid,
  Monitor,
  Music,
  Rocket,
  Rss,
  Scissors,
  Server,
  ShieldCheck,
  Star,
  Video,
  Waypoints,
  Zap,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { DesktopWidget, WidgetKind } from "./desktopApi";

export interface WidgetKindMeta {
  kind: WidgetKind;
  /** 固定所属模块；通用模块卡为 null（由 moduleId 决定） */
  moduleId: string | null;
  icon: LucideIcon;
  titleKey: string;
  defaultWidth: number;
  defaultHeight: number;
  minWidth: number;
  minHeight: number;
}

export const WIDGET_META: Record<WidgetKind, WidgetKindMeta> = {
  "desktop-container": {
    kind: "desktop-container",
    moduleId: null,
    icon: LayoutGrid,
    titleKey: "desktop.kindContainer",
    defaultWidth: 440,
    defaultHeight: 380,
    minWidth: 280,
    minHeight: 220,
  },
  "module-card": {
    kind: "module-card",
    moduleId: null,
    icon: AppWindow,
    titleKey: "desktop.kindModuleCard",
    defaultWidth: 220,
    defaultHeight: 132,
    minWidth: 160,
    minHeight: 104,
  },
  music: {
    kind: "music",
    moduleId: "music",
    icon: Music,
    titleKey: "desktop.kindMusic",
    defaultWidth: 340,
    defaultHeight: 148,
    minWidth: 260,
    minHeight: 112,
  },
  tasks: {
    kind: "tasks",
    moduleId: "tasks",
    icon: CalendarDays,
    titleKey: "desktop.kindTasks",
    defaultWidth: 320,
    defaultHeight: 340,
    minWidth: 240,
    minHeight: 180,
  },
  favorites: {
    kind: "favorites",
    moduleId: "favorites",
    icon: Star,
    titleKey: "desktop.kindFavorites",
    defaultWidth: 340,
    defaultHeight: 300,
    minWidth: 260,
    minHeight: 180,
  },
  "buddy-credit": {
    kind: "buddy-credit",
    moduleId: "buddy",
    icon: Coins,
    titleKey: "desktop.kindBuddyCredit",
    defaultWidth: 340,
    defaultHeight: 240,
    minWidth: 260,
    minHeight: 160,
  },
  "buddy-2api": {
    kind: "buddy-2api",
    moduleId: "buddy",
    icon: Zap,
    titleKey: "desktop.kindBuddyTwoApi",
    defaultWidth: 340,
    defaultHeight: 230,
    minWidth: 260,
    minHeight: 160,
  },
  translate: {
    kind: "translate",
    moduleId: "translate",
    icon: Languages,
    titleKey: "desktop.kindTranslate",
    defaultWidth: 360,
    defaultHeight: 250,
    minWidth: 280,
    minHeight: 180,
  },
  picky: {
    kind: "picky",
    moduleId: "picky",
    icon: Bookmark,
    titleKey: "desktop.kindPicky",
    defaultWidth: 340,
    defaultHeight: 300,
    minWidth: 260,
    minHeight: 180,
  },
  mihomo: {
    kind: "mihomo",
    moduleId: "mihomo",
    icon: Waypoints,
    titleKey: "desktop.kindMihomo",
    defaultWidth: 340,
    defaultHeight: 240,
    minWidth: 260,
    minHeight: 170,
  },
  clipboard: {
    kind: "clipboard",
    moduleId: "clipboard",
    icon: Clipboard,
    titleKey: "desktop.kindClipboard",
    defaultWidth: 340,
    defaultHeight: 320,
    minWidth: 260,
    minHeight: 180,
  },
  otp: {
    kind: "otp",
    moduleId: "otp",
    icon: KeyRound,
    titleKey: "desktop.kindOtp",
    defaultWidth: 340,
    defaultHeight: 320,
    minWidth: 260,
    minHeight: 180,
  },
  screenshot: {
    kind: "screenshot",
    moduleId: "screenshot",
    icon: Scissors,
    titleKey: "desktop.kindScreenshot",
    defaultWidth: 340,
    defaultHeight: 280,
    minWidth: 260,
    minHeight: 180,
  },
  launcher: {
    kind: "launcher",
    moduleId: "launcher",
    icon: Rocket,
    titleKey: "desktop.kindLauncher",
    defaultWidth: 340,
    defaultHeight: 300,
    minWidth: 260,
    minHeight: 180,
  },
  rdp: {
    kind: "rdp",
    moduleId: "rdp",
    icon: Monitor,
    titleKey: "desktop.kindRdp",
    defaultWidth: 320,
    defaultHeight: 270,
    minWidth: 240,
    minHeight: 170,
  },
  cert: {
    kind: "cert",
    moduleId: "cert",
    icon: ShieldCheck,
    titleKey: "desktop.kindCert",
    defaultWidth: 340,
    defaultHeight: 280,
    minWidth: 260,
    minHeight: 180,
  },
  network: {
    kind: "network",
    moduleId: "network",
    icon: Activity,
    titleKey: "desktop.kindNetwork",
    defaultWidth: 340,
    defaultHeight: 230,
    minWidth: 260,
    minHeight: 160,
  },
  "http-server": {
    kind: "http-server",
    moduleId: "httpServer",
    icon: Server,
    titleKey: "desktop.kindHttpServer",
    defaultWidth: 320,
    defaultHeight: 220,
    minWidth: 240,
    minHeight: 140,
  },
  "rtsp-server": {
    kind: "rtsp-server",
    moduleId: "rtspServer",
    icon: Video,
    titleKey: "desktop.kindRtspServer",
    defaultWidth: 340,
    defaultHeight: 230,
    minWidth: 250,
    minHeight: 150,
  },
  service: {
    kind: "service",
    moduleId: "node",
    icon: Boxes,
    titleKey: "desktop.kindService",
    defaultWidth: 340,
    defaultHeight: 260,
    minWidth: 260,
    minHeight: 160,
  },
  "api-history": {
    kind: "api-history",
    moduleId: "api",
    icon: FlaskConical,
    titleKey: "desktop.kindApiHistory",
    defaultWidth: 360,
    defaultHeight: 280,
    minWidth: 280,
    minHeight: 180,
  },
  "ai-usage": {
    kind: "ai-usage",
    moduleId: "ai",
    icon: Bot,
    titleKey: "desktop.kindAiUsage",
    defaultWidth: 340,
    defaultHeight: 260,
    minWidth: 260,
    minHeight: 160,
  },
  news: {
    kind: "news",
    moduleId: "news",
    icon: Rss,
    titleKey: "desktop.kindNews",
    defaultWidth: 360,
    defaultHeight: 320,
    minWidth: 280,
    minHeight: 180,
  },
};

/** 面板选择器展示顺序。 */
export const WIDGET_KIND_ORDER: WidgetKind[] = [
  "desktop-container",
  "module-card",
  "music",
  "tasks",
  "favorites",
  "buddy-credit",
  "buddy-2api",
  "translate",
  "picky",
  "mihomo",
  "clipboard",
  "otp",
  "screenshot",
  "launcher",
  "rdp",
  "cert",
  "network",
  "http-server",
  "rtsp-server",
  "service",
  "api-history",
  "ai-usage",
  "news",
];

/** 组件所属模块（固定模块组件或通用模块卡的目标模块）。 */
export function moduleOfWidget(widget: Pick<DesktopWidget, "kind" | "moduleId">): string | null {
  if (widget.kind === "module-card") return widget.moduleId;
  return WIDGET_META[widget.kind]?.moduleId ?? null;
}

/** 组件所属模块是否被禁用（容器与通用模块卡无固定模块，恒可用）。 */
export function isWidgetModuleDisabled(
  widget: Pick<DesktopWidget, "kind" | "moduleId">,
  disabledModules: string[],
): boolean {
  const moduleId = moduleOfWidget(widget);
  return !!moduleId && disabledModules.includes(moduleId);
}

/** 通用模块卡可选的模块 id（排除桌面模块本身，且排除被禁用的模块由调用处判断）。 */
export function moduleCardCandidates(allModuleIds: string[]): string[] {
  return allModuleIds.filter((id) => id !== "desktop");
}

/** 重置组件位置时的初始坐标（与后端首个添加位置一致）。 */
export function resetWidgetPosition(index: number): { x: number; y: number } {
  const slot = Math.max(0, index) % 10;
  return { x: 24 + slot * 28, y: 24 + slot * 28 };
}
