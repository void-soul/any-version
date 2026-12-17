import { describe, expect, it } from "vitest";
import {
  COLOR_FORMATS,
  cycleColorFormat,
  formatColor,
  parseHexColor,
  rgbToHex,
  rgbToHsb,
  rgbToHsl,
} from "./colorFormat";

describe("color formats", () => {
  it("解析 #rgb / #rrggbb 并输出小写 hex", () => {
    expect(parseHexColor("#ef4444")).toEqual({ r: 239, g: 68, b: 68 });
    expect(parseHexColor("#0f0")).toEqual({ r: 0, g: 255, b: 0 });
    expect(parseHexColor("not-a-color")).toEqual({ r: 0, g: 0, b: 0 });
    expect(rgbToHex(59, 130, 246)).toBe("#3b82f6");
  });

  it("RGB 转 HSL / HSB 并对常见颜色取整", () => {
    expect(rgbToHsl(255, 0, 0)).toEqual({ h: 0, s: 100, l: 50 });
    expect(rgbToHsl(255, 255, 255)).toEqual({ h: 0, s: 0, l: 100 });
    expect(rgbToHsl(59, 130, 246)).toEqual({ h: 217, s: 91, l: 60 });
    expect(rgbToHsb(255, 0, 0)).toEqual({ h: 0, s: 100, b: 100 });
    expect(rgbToHsb(0, 0, 0)).toEqual({ h: 0, s: 0, b: 0 });
    expect(rgbToHsb(59, 130, 246)).toEqual({ h: 217, s: 76, b: 96 });
  });

  it("按格式输出可复制的色值字符串", () => {
    expect(formatColor("#3b82f6", "hex")).toBe("#3B82F6");
    expect(formatColor("#3b82f6", "rgb")).toBe("rgb(59, 130, 246)");
    expect(formatColor("#3b82f6", "hsl")).toBe("hsl(217, 91%, 60%)");
    expect(formatColor("#3b82f6", "hsb")).toBe("hsb(217, 76%, 96%)");
  });

  it("格式循环在 HEX/RGB/HSL/HSB 间回绕", () => {
    expect(COLOR_FORMATS).toEqual(["hex", "rgb", "hsl", "hsb"]);
    expect(cycleColorFormat("hex")).toBe("rgb");
    expect(cycleColorFormat("hsb")).toBe("hex");
    expect(cycleColorFormat("hex", -1)).toBe("hsb");
  });
});
