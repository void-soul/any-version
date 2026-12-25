import { describe, expect, it } from "vitest";
import type { ScannedProgram } from "../types";
import { desktopSourceLabelKey, filterDesktopApps } from "../DesktopAppsTab.model";

const items: ScannedProgram[] = [
  {
    name: "J-Flash V9.82",
    target: "D:\\Program Files\\SEGGER\\JLink_V982\\JFlash.exe",
    category: "public",
    isDir: false,
  },
  {
    name: "J-Link Commander V9.82",
    target: "D:\\Program Files\\SEGGER\\JLink_V982\\JLink.exe",
    category: "public",
    isDir: false,
  },
  {
    name: "Kira",
    target: "C:\\Users\\Administrator\\AppData\\Local\\AnyVersion\\kira.exe",
    category: "personal",
    isDir: false,
  },
];

describe("DesktopAppsTab model", () => {
  it("matches search query case-insensitively against name and target path", () => {
    expect(filterDesktopApps(items, "  j-flash ").map((p) => p.name)).toEqual(["J-Flash V9.82"]);
    expect(filterDesktopApps(items, "SEGGER").map((p) => p.name)).toEqual([
      "J-Flash V9.82",
      "J-Link Commander V9.82",
    ]);
    expect(filterDesktopApps(items, "").map((p) => p.name)).toHaveLength(3);
    expect(filterDesktopApps(items, "not-present")).toHaveLength(0);
  });

  it("maps desktop source category to localized label keys with safe fallback", () => {
    expect(desktopSourceLabelKey("personal")).toBe("additem.desktopPersonal");
    expect(desktopSourceLabelKey("public")).toBe("additem.desktopPublic");
    expect(desktopSourceLabelKey("C:\\folder")).toBe("");
    expect(desktopSourceLabelKey(null)).toBe("");
  });
});
