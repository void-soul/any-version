import type { ComponentType } from "react";
import type { WidgetKind, WidgetProps } from "./desktopApi";
import ModuleCardWidget from "./ModuleCardWidget";
import MusicWidget from "./MusicWidget";
import TasksWidget from "./TasksWidget";
import FavoritesWidget from "./FavoritesWidget";
import BuddyCreditWidget from "./BuddyCreditWidget";
import BuddyTwoApiWidget from "./BuddyTwoApiWidget";
import TranslateWidget from "./TranslateWidget";
import PickyWidget from "./PickyWidget";
import DesktopContainerWidget from "./DesktopContainerWidget";
import MihomoWidget from "./MihomoWidget";
import ClipboardWidget from "./ClipboardWidget";
import OtpWidget from "./OtpWidget";
import ScreenshotWidget from "./ScreenshotWidget";
import LauncherWidget from "./LauncherWidget";
import RdpWidget from "./RdpWidget";
import CertWidget from "./CertWidget";
import NetworkWidget from "./NetworkWidget";
import HttpServerWidget from "./HttpServerWidget";
import RtspServerWidget from "./RtspServerWidget";
import ServiceWidget from "./ServiceWidget";
import ApiHistoryWidget from "./ApiHistoryWidget";
import AiUsageWidget from "./AiUsageWidget";
import NewsWidget from "./NewsWidget";

/** 组件类型 → 渲染组件映射（元数据在 widgetMeta.ts，便于纯函数单测）。 */
export const WIDGET_COMPONENTS: Record<WidgetKind, ComponentType<WidgetProps>> = {
  "desktop-container": DesktopContainerWidget,
  "module-card": ModuleCardWidget,
  music: MusicWidget,
  tasks: TasksWidget,
  favorites: FavoritesWidget,
  "buddy-credit": BuddyCreditWidget,
  "buddy-2api": BuddyTwoApiWidget,
  translate: TranslateWidget,
  picky: PickyWidget,
  mihomo: MihomoWidget,
  clipboard: ClipboardWidget,
  otp: OtpWidget,
  screenshot: ScreenshotWidget,
  launcher: LauncherWidget,
  rdp: RdpWidget,
  cert: CertWidget,
  network: NetworkWidget,
  "http-server": HttpServerWidget,
  "rtsp-server": RtspServerWidget,
  service: ServiceWidget,
  "api-history": ApiHistoryWidget,
  "ai-usage": AiUsageWidget,
  news: NewsWidget,
};
