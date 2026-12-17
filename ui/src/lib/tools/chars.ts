/** Characters you can't see: names for them, finding them, removing them. */

/**
 * Invisible or look-alike characters worth pointing out (beyond plain spaces,
 * tabs and line breaks): C0/C1 controls, no-break and odd-width spaces,
 * zero-width characters, bidi controls, the BOM.
 */
export const INVISIBLE_RE =
  /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u00a0\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180e\u2000-\u200f\u2028-\u202f\u205f-\u2064\u2066-\u206f\u3000\u3164\ufeff\ufff9-\ufffb]/;

export const INVISIBLE_GLOBAL = new RegExp(INVISIBLE_RE.source, 'g');

const NAMES: Record<number, [string, string]> = {
  0x00: ['NUL', 'NULL'], 0x07: ['BEL', 'BELL'], 0x08: ['BS', 'BACKSPACE'], 0x0b: ['VT', 'LINE TABULATION'],
  0x0c: ['FF', 'FORM FEED'], 0x1b: ['ESC', 'ESCAPE'], 0x7f: ['DEL', 'DELETE'],
  0x85: ['NEL', 'NEXT LINE'], 0xa0: ['NBSP', 'NO-BREAK SPACE'], 0xad: ['SHY', 'SOFT HYPHEN'],
  0x34f: ['CGJ', 'COMBINING GRAPHEME JOINER'], 0x61c: ['ALM', 'ARABIC LETTER MARK'],
  0x115f: ['HCF', 'HANGUL CHOSEONG FILLER'], 0x1160: ['HJF', 'HANGUL JUNGSEONG FILLER'],
  0x180e: ['MVS', 'MONGOLIAN VOWEL SEPARATOR'],
  0x2000: ['NQSP', 'EN QUAD'], 0x2001: ['MQSP', 'EM QUAD'], 0x2002: ['ENSP', 'EN SPACE'], 0x2003: ['EMSP', 'EM SPACE'],
  0x2004: ['3/MSP', 'THREE-PER-EM SPACE'], 0x2005: ['4/MSP', 'FOUR-PER-EM SPACE'], 0x2006: ['6/MSP', 'SIX-PER-EM SPACE'],
  0x2007: ['FSP', 'FIGURE SPACE'], 0x2008: ['PSP', 'PUNCTUATION SPACE'], 0x2009: ['THSP', 'THIN SPACE'],
  0x200a: ['HSP', 'HAIR SPACE'], 0x200b: ['ZWSP', 'ZERO WIDTH SPACE'], 0x200c: ['ZWNJ', 'ZERO WIDTH NON-JOINER'],
  0x200d: ['ZWJ', 'ZERO WIDTH JOINER'], 0x200e: ['LRM', 'LEFT-TO-RIGHT MARK'], 0x200f: ['RLM', 'RIGHT-TO-LEFT MARK'],
  0x2028: ['LSEP', 'LINE SEPARATOR'], 0x2029: ['PSEP', 'PARAGRAPH SEPARATOR'],
  0x202a: ['LRE', 'LEFT-TO-RIGHT EMBEDDING'], 0x202b: ['RLE', 'RIGHT-TO-LEFT EMBEDDING'],
  0x202c: ['PDF', 'POP DIRECTIONAL FORMATTING'], 0x202d: ['LRO', 'LEFT-TO-RIGHT OVERRIDE'],
  0x202e: ['RLO', 'RIGHT-TO-LEFT OVERRIDE'], 0x202f: ['NNBSP', 'NARROW NO-BREAK SPACE'],
  0x205f: ['MMSP', 'MEDIUM MATHEMATICAL SPACE'], 0x2060: ['WJ', 'WORD JOINER'],
  0x2061: ['FA', 'FUNCTION APPLICATION'], 0x2062: ['IT', 'INVISIBLE TIMES'], 0x2063: ['IS', 'INVISIBLE SEPARATOR'],
  0x2064: ['IP', 'INVISIBLE PLUS'], 0x2066: ['LRI', 'LEFT-TO-RIGHT ISOLATE'], 0x2067: ['RLI', 'RIGHT-TO-LEFT ISOLATE'],
  0x2068: ['FSI', 'FIRST STRONG ISOLATE'], 0x2069: ['PDI', 'POP DIRECTIONAL ISOLATE'],
  0x3000: ['IDSP', 'IDEOGRAPHIC SPACE'], 0x3164: ['HF', 'HANGUL FILLER'], 0xfeff: ['BOM', 'ZERO WIDTH NO-BREAK SPACE (BOM)'],
};

export function charName(code: number): { short: string; name: string } {
  const n = NAMES[code];
  if (n) return { short: n[0], name: n[1] };
  if (code < 0x20) return { short: `^${String.fromCharCode(code + 64)}`, name: 'CONTROL CHARACTER' };
  if (code >= 0x80 && code <= 0x9f) return { short: 'C1', name: 'C1 CONTROL CHARACTER' };
  return { short: `U+${code.toString(16).toUpperCase()}`, name: 'INVISIBLE CHARACTER' };
}

export interface CharCount {
  code: number;
  count: number;
  /** Line (from 1) and column (from 1) of the first one. */
  line: number;
  col: number;
}

/** Every invisible character in `text`, counted, in order of first appearance. */
export function findInvisibles(text: string): CharCount[] {
  const seen = new Map<number, CharCount>();
  let line = 1;
  let lineStart = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    if (c === 10) {
      line++;
      lineStart = i + 1;
      continue;
    }
    if (!INVISIBLE_RE.test(text[i])) continue;
    const e = seen.get(c);
    if (e) e.count++;
    else seen.set(c, { code: c, count: 1, line, col: i - lineStart + 1 });
  }
  return [...seen.values()];
}

/** Line endings in a text, counted. */
export function countLineEndings(text: string): { lf: number; crlf: number; cr: number } {
  let lf = 0, crlf = 0, cr = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    if (c === 10) lf++;
    else if (c === 13) {
      if (text.charCodeAt(i + 1) === 10) {
        crlf++;
        i++;
      } else cr++;
    }
  }
  return { lf, crlf, cr };
}

/** No-break and odd-width spaces become plain spaces; zero-width, bidi and control characters go; tabs and line breaks stay. */
export function cleanInvisibles(text: string): string {
  return text.replace(INVISIBLE_GLOBAL, (ch) => {
    const c = ch.charCodeAt(0);
    if (c === 0xa0 || c === 0x202f || c === 0x3000 || c === 0x205f || (c >= 0x2000 && c <= 0x200a)) return ' ';
    if (c === 0x2028 || c === 0x2029 || c === 0x85) return '\n';
    return '';
  });
}
