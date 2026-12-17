/** 取色值格式转换与格式化（纯函数，便于单测）。 */
export type ColorFormat = "hex" | "rgb" | "hsl" | "hsb";

export const COLOR_FORMATS: readonly ColorFormat[] = ["hex", "rgb", "hsl", "hsb"];

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface Hsl {
  h: number;
  s: number;
  l: number;
}

export interface Hsb {
  h: number;
  s: number;
  b: number;
}

function clampByte(value: number): number {
  return Math.min(255, Math.max(0, Math.round(value)));
}

/** 解析 #rgb / #rrggbb 为 RGB；无法解析时退回黑色。 */
export function parseHexColor(color: string): Rgb {
  const raw = color.trim().replace(/^#/, "");
  const hex = raw.length === 3 ? raw.split("").map((ch) => ch + ch).join("") : raw;
  if (!/^[0-9a-fA-F]{6}$/.test(hex)) return { r: 0, g: 0, b: 0 };
  return {
    r: parseInt(hex.slice(0, 2), 16),
    g: parseInt(hex.slice(2, 4), 16),
    b: parseInt(hex.slice(4, 6), 16),
  };
}

/** RGB 转小写 #rrggbb。 */
export function rgbToHex(r: number, g: number, b: number): string {
  const toHex = (value: number) => clampByte(value).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

/** RGB → HSL（色相 0-360，饱和度/亮度 0-100 取整）。 */
export function rgbToHsl(r: number, g: number, b: number): Hsl {
  const rn = clampByte(r) / 255;
  const gn = clampByte(g) / 255;
  const bn = clampByte(b) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l: Math.round(l * 100) };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) h = ((gn - bn) / d + (gn < bn ? 6 : 0)) / 6;
  else if (max === gn) h = ((bn - rn) / d + 2) / 6;
  else h = ((rn - gn) / d + 4) / 6;
  return { h: Math.round(h * 360) % 360, s: Math.round(s * 100), l: Math.round(l * 100) };
}

/** RGB → HSB/HSV（色相 0-360，饱和度/明度 0-100 取整）。 */
export function rgbToHsb(r: number, g: number, b: number): Hsb {
  const rn = clampByte(r) / 255;
  const gn = clampByte(g) / 255;
  const bn = clampByte(b) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const s = max === 0 ? 0 : d / max;
  let h = 0;
  if (d !== 0) {
    if (max === rn) h = ((gn - bn) / d + (gn < bn ? 6 : 0)) / 6;
    else if (max === gn) h = ((bn - rn) / d + 2) / 6;
    else h = ((rn - gn) / d + 4) / 6;
  }
  return { h: Math.round(h * 360) % 360, s: Math.round(s * 100), b: Math.round(max * 100) };
}

/** 按指定格式格式化颜色值（HEX 使用大写 #RRGGBB）。 */
export function formatColor(color: string, format: ColorFormat): string {
  const { r, g, b } = parseHexColor(color);
  if (format === "rgb") return `rgb(${r}, ${g}, ${b})`;
  if (format === "hsl") {
    const { h, s, l } = rgbToHsl(r, g, b);
    return `hsl(${h}, ${s}%, ${l}%)`;
  }
  if (format === "hsb") {
    const { h, s, b: brightness } = rgbToHsb(r, g, b);
    return `hsb(${h}, ${s}%, ${brightness}%)`;
  }
  return rgbToHex(r, g, b).toUpperCase();
}

/** 循环切换颜色格式：HEX → RGB → HSL → HSB。 */
export function cycleColorFormat(current: ColorFormat, step = 1): ColorFormat {
  const index = COLOR_FORMATS.indexOf(current);
  const start = index < 0 ? 0 : index;
  const count = COLOR_FORMATS.length;
  return COLOR_FORMATS[(((start + step) % count) + count) % count];
}
