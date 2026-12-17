/** CSS colours: #hex, rgb(), hsl(). */

export interface Rgba {
  r: number; // 0–255
  g: number;
  b: number;
  a: number; // 0–1
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function channel(s: string, max: number): number | null {
  const t = s.trim();
  if (/^-?\d+(\.\d+)?%$/.test(t)) return clamp((parseFloat(t) / 100) * max, 0, max);
  if (/^-?\d+(\.\d+)?$/.test(t)) return clamp(parseFloat(t), 0, max);
  return null;
}

function alpha(s: string | undefined): number | null {
  if (s === undefined) return 1;
  const t = s.trim();
  if (/^\d+(\.\d+)?%$/.test(t)) return clamp(parseFloat(t) / 100, 0, 1);
  if (/^\d*(\.\d+)?$/.test(t) && t !== '') return clamp(parseFloat(t), 0, 1);
  return null;
}

export function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const S = s / 100, L = l / 100;
  const k = (n: number) => (n + h / 30) % 12;
  const a = S * Math.min(L, 1 - L);
  const f = (n: number) => L - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [f(0) * 255, f(8) * 255, f(4) * 255];
}

export function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const R = r / 255, G = g / 255, B = b / 255;
  const max = Math.max(R, G, B), min = Math.min(R, G, B);
  const L = (max + min) / 2;
  const d = max - min;
  let H = 0, S = 0;
  if (d) {
    S = d / (1 - Math.abs(2 * L - 1));
    if (max === R) H = ((G - B) / d) % 6;
    else if (max === G) H = (B - R) / d + 2;
    else H = (R - G) / d + 4;
    H *= 60;
    if (H < 0) H += 360;
  }
  return [Math.round(H), Math.round(S * 100), Math.round(L * 100)];
}

/** Parse a CSS colour in hex, rgb()/rgba() or hsl()/hsla() form. */
export function parseColor(input: string): Rgba | null {
  const s = input.trim();
  let m = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(s);
  if (m) {
    let h = m[1];
    if (h.length <= 4) h = [...h].map((c) => c + c).join('');
    const n = (i: number) => parseInt(h.slice(i, i + 2), 16);
    return { r: n(0), g: n(2), b: n(4), a: h.length === 8 ? Math.round((n(6) / 255) * 1000) / 1000 : 1 };
  }
  m = /^rgba?\(\s*([^,\s/)]+)[\s,]+([^,\s/)]+)[\s,]+([^,\s/)]+)\s*(?:[,/]\s*([^)\s]+)\s*)?\)$/i.exec(s);
  if (m) {
    const [r, g, b] = [channel(m[1], 255), channel(m[2], 255), channel(m[3], 255)];
    const a = alpha(m[4]);
    if (r === null || g === null || b === null || a === null) return null;
    return { r: Math.round(r), g: Math.round(g), b: Math.round(b), a };
  }
  m = /^hsla?\(\s*(-?[\d.]+)(?:deg)?[\s,]+([\d.]+)%[\s,]+([\d.]+)%\s*(?:[,/]\s*([^)\s]+)\s*)?\)$/i.exec(s);
  if (m) {
    const h = ((parseFloat(m[1]) % 360) + 360) % 360;
    const a = alpha(m[4]);
    if (a === null) return null;
    const [r, g, b] = hslToRgb(h, clamp(parseFloat(m[2]), 0, 100), clamp(parseFloat(m[3]), 0, 100));
    return { r: Math.round(r), g: Math.round(g), b: Math.round(b), a };
  }
  return null;
}

const hx = (n: number) => Math.round(n).toString(16).padStart(2, '0');

export function toHexColor(c: Rgba): string {
  return `#${hx(c.r)}${hx(c.g)}${hx(c.b)}${c.a < 1 ? hx(c.a * 255) : ''}`;
}

export function toRgbString(c: Rgba): string {
  return c.a < 1 ? `rgba(${c.r}, ${c.g}, ${c.b}, ${c.a})` : `rgb(${c.r}, ${c.g}, ${c.b})`;
}

export function toHslString(c: Rgba): string {
  const [h, s, l] = rgbToHsl(c.r, c.g, c.b);
  return c.a < 1 ? `hsla(${h}, ${s}%, ${l}%, ${c.a})` : `hsl(${h}, ${s}%, ${l}%)`;
}

/** WCAG relative luminance. */
export function luminance(c: Rgba): number {
  const f = (v: number) => {
    const x = v / 255;
    return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
}

/** WCAG contrast ratio between two colours (1–21). */
export function contrast(a: Rgba, b: Rgba): number {
  const la = luminance(a), lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** "AAA", "AA", "AA large" or "fails", for normal text. */
export function wcagGrade(ratio: number): string {
  if (ratio >= 7) return 'AAA';
  if (ratio >= 4.5) return 'AA';
  if (ratio >= 3) return 'AA large text only';
  return 'fails';
}

export const COLOR_PATTERN = /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b|\b(?:rgba?|hsla?)\([^()\n]{5,40}\)/g;
