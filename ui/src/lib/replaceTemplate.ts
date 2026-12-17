/**
 * Replacement templates — what the replace field means. The same rules run in
 * the backend (src/replace.rs) for replace across files; both are tested from
 * one fixture, tests/fixtures/replace_template.json.
 *
 * With regex off the replacement is literal. With regex on:
 *
 * - `$0` / `$&` the whole match; `$1`…`$99`, `${1}` a numbered group (`$12`
 *   is group 12 if there is one, else group 1 and a "2"); `${name}` a named
 *   group; `$$` a dollar sign;
 * - `\n` `\t` `\r` `\\`;
 * - `\U` … `\E` and `\L` … `\E` upper / lower case until `\E`; `\u` / `\l`
 *   the next character;
 * - `\#`, `${#}` a counter from 1 (one per replaced hit); `${#:3}` zero-pads
 *   it to 3 digits.
 *
 * A reference to a group that doesn't exist is kept as typed (`$5` stays
 * `$5`): a price in a replacement shouldn't vanish. A group that exists but
 * didn't take part in the match is empty. Any other `\x` is kept as typed.
 *
 * Preserve case shapes the replacement like the text it replaces (all upper,
 * all lower, first letter upper or lower). It is skipped when the template
 * sets case itself.
 */

type CaseMode = 'upper' | 'lower' | 'none';

export type Part =
  | { t: 'lit'; s: string }
  /** `$1`, `$12` (resolved against the groups the pattern has), or `${12}` (exact). */
  | { t: 'num'; digits: string; braced: boolean; raw: string }
  | { t: 'name'; name: string; raw: string }
  | { t: 'whole' }
  | { t: 'counter'; width: number }
  | { t: 'case'; mode: CaseMode }
  | { t: 'once'; mode: 'upper' | 'lower' };

export interface Template {
  parts: Part[];
  /** Uses `\U` `\L` `\u` `\l` — preserve case then stays out of the way. */
  setsCase: boolean;
}

/** What a template is expanded against: one match. */
export interface MatchInfo {
  /** The matched text. */
  text: string;
  /** Group texts by number, the whole match first; undefined = didn't take part. */
  groups: (string | undefined)[];
  /** Named groups the pattern has (a name maps to undefined when it didn't take part). */
  named?: Record<string, string | undefined>;
}

const NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;

export function parseTemplate(src: string, regex: boolean): Template {
  if (!regex) return { parts: src ? [{ t: 'lit', s: src }] : [], setsCase: false };
  const parts: Part[] = [];
  let setsCase = false;
  const lit = (s: string) => {
    const last = parts[parts.length - 1];
    if (last?.t === 'lit') last.s += s;
    else parts.push({ t: 'lit', s });
  };
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === '$') {
      const n = src[i + 1];
      if (n === '$') { lit('$'); i += 2; continue; }
      if (n === '&') { parts.push({ t: 'whole' }); i += 2; continue; }
      if (n !== undefined && n >= '0' && n <= '9') {
        const two = src[i + 2] !== undefined && src[i + 2] >= '0' && src[i + 2] <= '9';
        const digits = two ? src.slice(i + 1, i + 3) : n;
        parts.push({ t: 'num', digits, braced: false, raw: '$' + digits });
        i += 1 + digits.length;
        continue;
      }
      if (n === '{') {
        const close = src.indexOf('}', i + 2);
        if (close !== -1) {
          const inner = src.slice(i + 2, close);
          const raw = src.slice(i, close + 1);
          let pad: RegExpMatchArray | null;
          if (/^\d+$/.test(inner)) parts.push({ t: 'num', digits: inner, braced: true, raw });
          else if (inner === '#') parts.push({ t: 'counter', width: 0 });
          else if ((pad = /^#:(\d{1,2})$/.exec(inner))) parts.push({ t: 'counter', width: parseInt(pad[1], 10) });
          else if (NAME.test(inner)) parts.push({ t: 'name', name: inner, raw });
          else lit(raw);
          i = close + 1;
          continue;
        }
      }
      lit('$');
      i += 1;
      continue;
    }
    if (c === '\\') {
      const n = src[i + 1];
      switch (n) {
        case 'n': lit('\n'); break;
        case 't': lit('\t'); break;
        case 'r': lit('\r'); break;
        case '\\': lit('\\'); break;
        case '#': parts.push({ t: 'counter', width: 0 }); break;
        case 'U': parts.push({ t: 'case', mode: 'upper' }); setsCase = true; break;
        case 'L': parts.push({ t: 'case', mode: 'lower' }); setsCase = true; break;
        case 'E': parts.push({ t: 'case', mode: 'none' }); break;
        case 'u': parts.push({ t: 'once', mode: 'upper' }); setsCase = true; break;
        case 'l': parts.push({ t: 'once', mode: 'lower' }); setsCase = true; break;
        case undefined: lit('\\'); i += 1; continue;
        default: lit('\\' + n);
      }
      i += 2;
      continue;
    }
    lit(c);
    i += 1;
  }
  return { parts, setsCase };
}

function firstChar(s: string): string {
  return String.fromCodePoint(s.codePointAt(0)!);
}

/** The template's text for one match; `counter` counts replaced hits from 1. */
export function expandTemplate(tpl: Template, m: MatchInfo, counter: number): string {
  let out = '';
  let mode: CaseMode = 'none';
  let once: 'upper' | 'lower' | null = null;
  const count = m.groups.length - 1;
  const emit = (s: string | undefined) => {
    if (!s) return;
    if (mode === 'upper') s = s.toUpperCase();
    else if (mode === 'lower') s = s.toLowerCase();
    if (once) {
      const f = firstChar(s);
      s = (once === 'upper' ? f.toUpperCase() : f.toLowerCase()) + s.slice(f.length);
      once = null;
    }
    out += s;
  };
  for (const p of tpl.parts) {
    switch (p.t) {
      case 'lit': emit(p.s); break;
      case 'whole': emit(m.text); break;
      case 'counter': emit(String(counter).padStart(p.width, '0')); break;
      case 'case': mode = p.mode; break;
      case 'once': once = p.mode; break;
      case 'name':
        if (m.named && Object.prototype.hasOwnProperty.call(m.named, p.name)) emit(m.named[p.name]);
        else emit(p.raw);
        break;
      case 'num': {
        const whole = parseInt(p.digits, 10);
        if (p.braced || p.digits.length === 1) {
          if (whole === 0) emit(m.text);
          else if (whole <= count) emit(m.groups[whole]);
          else emit(p.raw);
        } else if (whole >= 1 && whole <= count) {
          emit(m.groups[whole]);
        } else {
          // `$12` without a group 12: group 1, then a literal "2".
          const one = parseInt(p.digits[0], 10);
          if (one === 0) { emit(m.text); emit(p.digits[1]); }
          else if (one <= count) { emit(m.groups[one]); emit(p.digits[1]); }
          else emit(p.raw);
        }
        break;
      }
    }
  }
  return out;
}

const LETTER = /\p{Alphabetic}/u;

/** `replacement` shaped like `matched`: all upper, all lower, or its first letter's case. */
export function preserveCase(matched: string, replacement: string): string {
  if (!replacement) return replacement;
  const letters = [...matched].filter((ch) => LETTER.test(ch)).join('');
  if (!letters) return replacement;
  const upper = letters.toUpperCase();
  const lower = letters.toLowerCase();
  if (upper === lower) return replacement; // a script without case
  if (letters === upper && [...letters].length > 1) return replacement.toUpperCase();
  if (letters === lower) return replacement.toLowerCase();
  const f = firstChar(letters);
  const rf = firstChar(replacement);
  const rest = replacement.slice(rf.length);
  return f === f.toUpperCase() && f !== f.toLowerCase() ? rf.toUpperCase() + rest : rf.toLowerCase() + rest;
}

/** The replacement for one match. */
export function replacementFor(tpl: Template, m: MatchInfo, counter: number, keepCase: boolean): string {
  const s = expandTemplate(tpl, m, counter);
  return keepCase && !tpl.setsCase ? preserveCase(m.text, s) : s;
}

const sticky = new WeakMap<RegExp, RegExp>();

/**
 * The groups of the match of `re` spanning exactly [from, to) in `text` —
 * found again at that spot, so lookbehind sees the text before it. Falls back
 * to the bare text when the pattern doesn't match there exactly (a hit merged
 * from two terms).
 */
export function matchAt(re: RegExp | null, text: string, from: number, to: number): MatchInfo {
  const plain: MatchInfo = { text: text.slice(from, to), groups: [text.slice(from, to)] };
  if (!re) return plain;
  let s = sticky.get(re);
  if (!s) {
    s = new RegExp(re.source, re.flags.replace('g', '') + 'y');
    sticky.set(re, s);
  }
  s.lastIndex = from;
  const m = s.exec(text);
  if (!m || m.index !== from || m[0].length !== to - from) return plain;
  return { text: m[0], groups: [...m], named: m.groups ? { ...m.groups } : undefined };
}

/** Replace every non-empty match of a global `re` in `text` (what the fixture checks). */
export function replaceAllIn(text: string, re: RegExp, tpl: Template, keepCase: boolean): { text: string; count: number } {
  let out = '';
  let last = 0;
  let count = 0;
  re.lastIndex = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m[0].length === 0) {
      re.lastIndex += 1;
      continue;
    }
    count += 1;
    const info: MatchInfo = { text: m[0], groups: [...m], named: m.groups ? { ...m.groups } : undefined };
    out += text.slice(last, m.index) + replacementFor(tpl, info, count, keepCase);
    last = m.index + m[0].length;
  }
  return { text: out + text.slice(last), count };
}
