import { describe, expect, it } from "vitest";
import type { WidgetKind } from "./desktopApi";
import {
  WIDGET_KIND_ORDER,
  WIDGET_META,
  isWidgetAdded,
  isWidgetModuleDisabled,
  moduleOfWidget,
  resetWidgetPosition,
} from "./widgetMeta";

describe("WIDGET_META", () => {
  it("覆盖选择器顺序中的全部类型且字段自洽", () => {
    expect([...WIDGET_KIND_ORDER].sort()).toEqual(
      (Object.keys(WIDGET_META) as WidgetKind[]).sort(),
    );
    for (const kind of WIDGET_KIND_ORDER) {
      const meta = WIDGET_META[kind];
      expect(meta.kind).toBe(kind);
      expect(meta.titleKey.startsWith("desktop.kind")).toBe(true);
      expect(meta.minWidth).toBeLessThanOrEqual(meta.defaultWidth);
      expect(meta.minHeight).toBeLessThanOrEqual(meta.defaultHeight);
    }
  });

  it("固定模块组件映射到对应模块，容器无固定模块", () => {
    expect(WIDGET_META["desktop-container"].moduleId).toBeNull();
    expect(WIDGET_META.music.moduleId).toBe("music");
    expect(WIDGET_META.tasks.moduleId).toBe("tasks");
    expect(WIDGET_META.favorites.moduleId).toBe("favorites");
    expect(WIDGET_META["buddy-credit"].moduleId).toBe("buddy");
    expect(WIDGET_META["buddy-2api"].moduleId).toBe("buddy");
    expect(WIDGET_META.translate.moduleId).toBe("translate");
    expect(WIDGET_META.picky.moduleId).toBe("picky");
    expect(WIDGET_META.mihomo.moduleId).toBe("mihomo");
    expect(WIDGET_META.clipboard.moduleId).toBe("clipboard");
    expect(WIDGET_META.otp.moduleId).toBe("otp");
    expect(WIDGET_META.screenshot.moduleId).toBe("screenshot");
    expect(WIDGET_META.launcher.moduleId).toBe("launcher");
    expect(WIDGET_META.rdp.moduleId).toBe("rdp");
    expect(WIDGET_META.cert.moduleId).toBe("cert");
    expect(WIDGET_META.network.moduleId).toBe("network");
    expect(WIDGET_META["http-server"].moduleId).toBe("httpServer");
    expect(WIDGET_META["rtsp-server"].moduleId).toBe("rtspServer");
    expect(WIDGET_META.service.moduleId).toBe("node");
    expect(WIDGET_META["api-history"].moduleId).toBe("api");
    expect(WIDGET_META["ai-usage"].moduleId).toBe("ai");
    expect(WIDGET_META.news.moduleId).toBe("news");
  });
});

describe("组件模块归属", () => {
  it("moduleOfWidget 从元数据读取所属模块", () => {
    expect(moduleOfWidget({ kind: "picky" })).toBe("picky");
    expect(moduleOfWidget({ kind: "desktop-container" })).toBeNull();
  });

  it("isWidgetModuleDisabled 仅当所属模块被禁用时为真", () => {
    expect(isWidgetModuleDisabled({ kind: "music" }, ["music"])).toBe(true);
    expect(isWidgetModuleDisabled({ kind: "music" }, ["tasks"])).toBe(false);
    expect(isWidgetModuleDisabled({ kind: "desktop-container" }, ["music"])).toBe(false);
  });

  it("resetWidgetPosition 使用与后端一致的阶梯坐标并在 10 个槽位后回绕", () => {
    expect(resetWidgetPosition(0)).toEqual({ x: 24, y: 24 });
    expect(resetWidgetPosition(2)).toEqual({ x: 80, y: 80 });
    expect(resetWidgetPosition(10)).toEqual({ x: 24, y: 24 });
    expect(resetWidgetPosition(-1)).toEqual({ x: 24, y: 24 });
  });
});

describe("组件唯一性", () => {
  const existing = [{ kind: "music" as const }];

  it("按 kind 判断是否已添加", () => {
    expect(isWidgetAdded(existing, "music")).toBe(true);
    expect(isWidgetAdded(existing, "tasks")).toBe(false);
    expect(isWidgetAdded(existing, "desktop-container")).toBe(false);
  });
});
