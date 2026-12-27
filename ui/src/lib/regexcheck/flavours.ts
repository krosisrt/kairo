/**
 * The Regex Checker's flavours, and what is known about each before any
 * engine runs: which syntax it accepts (the feature table behind warnings and
 * Explain), how it spells a replacement, and how a pattern is written in
 * code. The engines themselves decide the actual results.
 */

export type FlavourId =
  | 'js' | 'python' | 'pcre2' | 'java' | 'dotnet' | 'perl' | 'icu'
  | 'bsdEre' | 'bsdBre' | 'gnuEre' | 'gnuBre' | 'postgres' | 'go' | 'rust';

/** The backend's engine names (Rust `Engine`, camelCase). */
export type BackendEngine =
  | 'rust' | 'go' | 'pcre2' | 'posixEre' | 'posixBre' | 'gnuEre' | 'gnuBre' | 'postgres'
  | 'perl' | 'python' | 'java' | 'dotnet' | 'icu';

export interface Flavour {
  id: FlavourId;
  label: string;
  /** What else uses it, or what it is ("PHP, R, grep -P, nginx"). */
  stands: string;
  engine: 'js' | BackendEngine;
  /** Shown beside the label when the result is a close approximation. */
  approx?: string;
}

/** The flavours as this system has them: the other system's grep is only nearly the same. */
export const flavoursFor = (mac: boolean): Flavour[] => [
  { id: 'js', label: 'JavaScript', stands: 'browsers, Node · Kairo’s Find', engine: 'js' },
  { id: 'python', label: 'Python', stands: 're module', engine: 'python' },
  { id: 'pcre2', label: 'PCRE2', stands: 'PHP, R, grep -P, nginx', engine: 'pcre2' },
  { id: 'java', label: 'Java', stands: 'java.util.regex, Kotlin', engine: 'java' },
  { id: 'dotnet', label: 'Windows / .NET', stands: 'C#, PowerShell', engine: 'dotnet' },
  { id: 'icu', label: 'macOS / Swift', stands: 'ICU, NSRegularExpression', engine: 'icu' },
  { id: 'gnuEre', label: 'Linux grep -E', stands: 'GNU, also sed -E, awk', engine: 'gnuEre', approx: mac ? 'close: GNU’s own library is Linux-only' : undefined },
  { id: 'gnuBre', label: 'Linux grep', stands: 'GNU, also sed', engine: 'gnuBre', approx: mac ? 'close: GNU’s own library is Linux-only' : undefined },
  { id: 'bsdEre', label: 'macOS grep -E', stands: 'BSD; its sed -E takes less', engine: 'posixEre', approx: mac ? undefined : 'close: run by this system’s own library' },
  { id: 'bsdBre', label: 'macOS grep', stands: 'BSD; its sed takes less', engine: 'posixBre', approx: mac ? undefined : 'close: run by this system’s own library' },
  { id: 'postgres', label: 'PostgreSQL', stands: '~, regexp_matches, regexp_replace', engine: 'postgres' },
  { id: 'perl', label: 'Perl', stands: 'perl, also sed -E on many scripts', engine: 'perl' },
  { id: 'go', label: 'Go', stands: 'RE2', engine: 'go', approx: 'close: checked with Rust’s engine (same design)' },
  { id: 'rust', label: 'Rust', stands: 'regex crate · Kairo’s Find in Files', engine: 'rust' },
];

// (Not $lib/shortcuts' isMac: a worker loads this file.)
export const FLAVOURS = flavoursFor(typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform || navigator.userAgent));

/** `text` up to `max` bytes of UTF-8, which is how the engines cut it too: one text for all. */
export function clipText(text: string, max: number): string {
  if (text.length * 3 <= max) return text;
  return text.slice(0, new TextEncoder().encodeInto(text, new Uint8Array(max)).read);
}

export const DEFAULT_FLAVOURS: FlavourId[] = ['js', 'python', 'pcre2', 'java', 'dotnet', 'icu', 'gnuEre', 'postgres'];

export const flavourById = (id: string): Flavour | undefined => FLAVOURS.find((f) => f.id === id);

// ── Feature table ────────────────────────────────────────────────────────────

/** y = accepted, n = rejected (or a different meaning), p = accepted with a limit or a twist. */
export type Support = 'y' | 'n' | 'p';

export interface Feature {
  id: string;
  /** Plain words, with the syntax in backticks. */
  name: string;
  /** Finds it in a pattern (escapes and character classes are not told apart: a first guess). */
  re: RegExp;
  /** Flavours that differ from "accepted"; everything else is y. */
  support: Partial<Record<FlavourId, Support>>;
  /** Per flavour, what the difference is. */
  notes?: Partial<Record<FlavourId, string>>;
}

const POSIX: FlavourId[] = ['bsdEre', 'bsdBre', 'gnuEre', 'gnuBre'];
const all = (ids: FlavourId[], s: Support) => Object.fromEntries(ids.map((i) => [i, s])) as Partial<Record<FlavourId, Support>>;

export const FEATURES: Feature[] = [
  {
    id: 'lookahead', name: 'Lookahead `(?=…)` `(?!…)`', re: /\(\?[=!]/,
    support: { ...all(POSIX, 'n'), go: 'n', rust: 'n' },
  },
  {
    id: 'lookbehind', name: 'Lookbehind `(?<=…)` `(?<!…)`', re: /\(\?<[=!]/,
    support: { ...all(POSIX, 'n'), go: 'n', rust: 'n', python: 'p', java: 'p', pcre2: 'p', icu: 'p', perl: 'p', postgres: 'p' },
    notes: { python: 'fixed width only', pcre2: 'limited length', java: 'bounded length', icu: 'bounded length', perl: 'up to 255 characters', postgres: 'no backreferences inside' },
  },
  {
    id: 'backref', name: 'Backreference `\\1`', re: /\\[1-9]/,
    support: { go: 'n', rust: 'n' },
  },
  {
    id: 'kname', name: 'Named backreference `\\k<n>`', re: /\\k<\w+>/,
    support: { ...all(POSIX, 'n'), python: 'n', go: 'n', rust: 'n', postgres: 'n' },
    notes: { python: 'written (?P=n)' },
  },
  {
    id: 'named', name: 'Named group `(?<n>…)`', re: /\(\?<[A-Za-z_]\w*>/,
    support: { ...all(POSIX, 'n'), python: 'n', postgres: 'n' },
    notes: { python: 'written (?P<n>…)', postgres: 'PostgreSQL has no named groups' },
  },
  {
    id: 'pnamed', name: 'Named group `(?P<n>…)`', re: /\(\?P<\w+>/,
    support: { ...all(POSIX, 'n'), js: 'n', java: 'n', dotnet: 'n', icu: 'n', postgres: 'n' },
    notes: { js: 'written (?<n>…)', java: 'written (?<n>…)', dotnet: 'written (?<n>…)', icu: 'written (?<n>…)' },
  },
  {
    id: 'atomic', name: 'Atomic group `(?>…)`', re: /\(\?>/,
    support: { ...all(POSIX, 'n'), js: 'n', go: 'n', rust: 'n', postgres: 'n', python: 'p' },
    notes: { python: 'Python 3.11 and later' },
  },
  {
    id: 'possessive', name: 'Possessive quantifier `*+` `++` `?+`', re: /(^|[^\\])[*+?}]\+/,
    support: { ...all(POSIX, 'n'), js: 'n', go: 'n', rust: 'n', dotnet: 'n', postgres: 'n', python: 'p' },
    notes: { python: 'Python 3.11 and later', dotnet: '.NET reads ++ as an error' },
  },
  {
    id: 'inline', name: 'Inline flags `(?i)`', re: /\(\?[imsxnU-]+[:)]/,
    support: { ...all(POSIX, 'n'), bsdEre: 'p', js: 'p', postgres: 'p' },
    notes: { bsdEre: 'in grep -E; its sed -E refuses it', js: 'only the scoped (?i:…) form, in the newest engines', postgres: 'only at the very start: (?i)…' },
  },
  {
    id: 'uprop', name: 'Unicode property `\\p{L}`', re: /\\[pP]\{/,
    support: { ...all(POSIX, 'n'), python: 'n', postgres: 'n', js: 'p' },
    notes: { js: 'needs the u flag' },
  },
  {
    id: 'anchors', name: 'String anchors `\\A` `\\z` `\\Z`', re: /\\[AzZ]/,
    support: { ...all(POSIX, 'n'), js: 'n', python: 'p', go: 'p', rust: 'p', postgres: 'p' },
    notes: { python: '\\Z means end of string; no \\z', go: '\\A and \\z only', rust: '\\A and \\z only', postgres: '\\A and \\Z only' },
  },
  {
    id: 'shorthand', name: 'Shorthands `\\d` `\\w` `\\s`', re: /\\[dwsDWS]/,
    support: { bsdEre: 'p', bsdBre: 'p', gnuEre: 'p', gnuBre: 'p', js: 'p', pcre2: 'p', java: 'p', go: 'p', perl: 'p' },
    notes: {
      bsdEre: 'ASCII only, in grep; its sed has none', bsdBre: 'ASCII only, in grep; its sed has none',
      gnuEre: '\\w \\s only; \\d is a plain d', gnuBre: '\\w \\s only; \\d is a plain d',
      js: 'ASCII only', pcre2: 'ASCII unless the u flag (UCP)', java: 'ASCII unless the u flag', go: 'ASCII only', perl: 'Unicode on Unicode text',
    },
  },
  {
    id: 'wordb', name: 'Word boundary `\\b`', re: /\\b/,
    support: { bsdEre: 'p', bsdBre: 'p', postgres: 'n' },
    notes: { bsdEre: 'in grep; its sed has none', bsdBre: 'in grep; its sed has none', postgres: '\\b is a backspace in PostgreSQL; a word boundary is \\y' },
  },
  {
    id: 'pgword', name: 'PostgreSQL word anchors `\\m` `\\M` `\\y` `\\Y`', re: /\\[mMyY]/,
    support: { ...Object.fromEntries(FLAVOURS.map((f) => [f.id, 'n'])), postgres: 'y' } as Partial<Record<FlavourId, Support>>,
    notes: { pcre2: 'an error', js: 'a plain letter', python: 'an error' },
  },
  {
    id: 'lazy', name: 'Lazy quantifier `*?` `+?`', re: /[*+}]\?/,
    support: { ...all(POSIX, 'n'), bsdEre: 'p' },
    notes: { bsdEre: 'in grep -E; its sed -E refuses it', gnuEre: 'read as an optional *, not a lazy one' },
  },
  {
    id: 'recursion', name: 'Recursion `(?R)` `(?1)`', re: /\(\?(?:R|[+-]?\d+|&\w+)\)/,
    support: { ...Object.fromEntries(FLAVOURS.map((f) => [f.id, 'n'])), pcre2: 'y', perl: 'y' } as Partial<Record<FlavourId, Support>>,
  },
  {
    id: 'conditional', name: 'Conditional `(?(1)…|…)`', re: /\(\?\(/,
    support: { ...Object.fromEntries(FLAVOURS.map((f) => [f.id, 'n'])), pcre2: 'y', python: 'y', dotnet: 'y', perl: 'y' } as Partial<Record<FlavourId, Support>>,
  },
  {
    id: 'posixclass', name: 'POSIX class `[[:digit:]]`', re: /\[\[:[a-z]+:\]\]/,
    support: { js: 'n', python: 'n', java: 'n', dotnet: 'n' },
    notes: { java: 'written \\p{Digit}', js: 'reads as a set of characters', python: 'reads as a set of characters' },
  },
];

export interface FoundFeature {
  feature: Feature;
}

export function detectFeatures(pattern: string): Feature[] {
  return FEATURES.filter((f) => f.re.test(pattern));
}

export function supportOf(f: Feature, id: FlavourId): Support {
  return f.support[id] ?? 'y';
}

/** The worst support among the features a pattern uses, per flavour. */
export function verdict(pattern: string, ids: FlavourId[]): Record<string, { support: Support; why: string[] }> {
  const used = detectFeatures(pattern);
  const out: Record<string, { support: Support; why: string[] }> = {};
  for (const id of ids) {
    let s: Support = 'y';
    const why: string[] = [];
    for (const f of used) {
      const v = supportOf(f, id);
      if (v === 'y') continue;
      if (v === 'n') s = 'n';
      else if (s === 'y') s = 'p';
      why.push(`${f.name.replace(/`/g, '')}${f.notes?.[id] ? `: ${f.notes[id]}` : v === 'n' ? ': not supported' : ''}`);
    }
    out[id] = { support: s, why };
  }
  return out;
}

// ── Tokens (for Explain and group names) ─────────────────────────────────────

export type TokenKind =
  | 'literal' | 'escape' | 'class' | 'anyChar' | 'anchor' | 'quantifier' | 'alternation'
  | 'groupOpen' | 'groupClose' | 'backref';

export interface Token {
  kind: TokenKind;
  text: string;
  /** Offset in the pattern. */
  at: number;
  /** For groupOpen: what kind of group. */
  group?: 'capture' | 'named' | 'nonCapture' | 'lookahead' | 'negLookahead' | 'lookbehind' | 'negLookbehind' | 'atomic' | 'flags' | 'other';
  name?: string;
}

/** Split a pattern into tokens, the common syntax of the Perl family (JavaScript, PCRE2, Python, Java…). */
export function tokenize(p: string): Token[] {
  const out: Token[] = [];
  let i = 0;
  while (i < p.length) {
    const c = p[i];
    const at = i;
    if (c === '\\') {
      const n = p[i + 1] ?? '';
      let len = 2;
      if (/[pPk]/.test(n) && /[{<]/.test(p[i + 2] ?? '')) {
        const close = p.indexOf(p[i + 2] === '{' ? '}' : '>', i + 3);
        len = close > 0 ? close - i + 1 : 2;
      } else if (n === 'x' && p[i + 2] === '{') {
        const close = p.indexOf('}', i + 3);
        len = close > 0 ? close - i + 1 : 2;
      } else if (n === 'x') len = 4;
      else if (n === 'u') len = 6;
      else if (/[1-9]/.test(n)) {
        let j = i + 1;
        while (j < p.length && /\d/.test(p[j])) j++;
        len = j - i;
      }
      const text = p.slice(i, i + len);
      out.push({ kind: /^\\(?:[1-9]|k<)/.test(text) ? 'backref' : 'escape', text, at });
      i += len;
    } else if (c === '[') {
      let j = i + 1;
      if (p[j] === '^') j++;
      if (p[j] === ']') j++;
      while (j < p.length && p[j] !== ']') {
        if (p[j] === '\\') j++;
        else if (p[j] === '[' && p[j + 1] === ':') {
          const close = p.indexOf(':]', j + 2);
          if (close > 0) j = close + 1;
        }
        j++;
      }
      out.push({ kind: 'class', text: p.slice(i, j + 1), at });
      i = j + 1;
    } else if (c === '(') {
      let group: Token['group'] = 'capture';
      let len = 1;
      let name: string | undefined;
      const rest = p.slice(i);
      let m: RegExpExecArray | null;
      if ((m = /^\(\?P?<([A-Za-z_]\w*)>/.exec(rest))) { group = 'named'; name = m[1]; len = m[0].length; }
      else if (rest.startsWith('(?:')) { group = 'nonCapture'; len = 3; }
      else if (rest.startsWith('(?=')) { group = 'lookahead'; len = 3; }
      else if (rest.startsWith('(?!')) { group = 'negLookahead'; len = 3; }
      else if (rest.startsWith('(?<=')) { group = 'lookbehind'; len = 4; }
      else if (rest.startsWith('(?<!')) { group = 'negLookbehind'; len = 4; }
      else if (rest.startsWith('(?>')) { group = 'atomic'; len = 3; }
      else if ((m = /^\(\?[a-zA-Z-]+[:)]/.exec(rest))) { group = 'flags'; len = m[0].length; }
      else if (rest.startsWith('(?')) { group = 'other'; len = 2; }
      out.push({ kind: 'groupOpen', text: p.slice(i, i + len), at, group, name });
      i += len;
    } else if (c === ')') {
      out.push({ kind: 'groupClose', text: ')', at });
      i++;
    } else if (c === '|') {
      out.push({ kind: 'alternation', text: '|', at });
      i++;
    } else if (c === '.') {
      out.push({ kind: 'anyChar', text: '.', at });
      i++;
    } else if (c === '^' || c === '$') {
      out.push({ kind: 'anchor', text: c, at });
      i++;
    } else if (c === '*' || c === '+' || c === '?' || (c === '{' && /^\{\d*,?\d*\}/.test(p.slice(i)))) {
      let len = c === '{' ? p.indexOf('}', i) - i + 1 : 1;
      if (p[i + len] === '?' || p[i + len] === '+') len++;
      out.push({ kind: 'quantifier', text: p.slice(i, i + len), at });
      i += len;
    } else {
      const last = out[out.length - 1];
      if (last?.kind === 'literal' && !/[*+?{]/.test(p[i + 1] ?? '')) last.text += c;
      else out.push({ kind: 'literal', text: c, at });
      i++;
    }
  }
  return out;
}

/** Each capturing group's name (index 0 is the whole match), as the Perl family numbers them. */
export function groupNames(pattern: string): (string | null)[] {
  const names: (string | null)[] = [null];
  for (const t of tokenize(pattern)) {
    if (t.kind !== 'groupOpen') continue;
    if (t.group === 'capture') names.push(null);
    else if (t.group === 'named') names.push(t.name ?? null);
  }
  return names;
}

// ── Explain ──────────────────────────────────────────────────────────────────

export interface ExplainRow {
  text: string;
  depth: number;
  means: string;
  /** Flavours that read it differently or not at all. */
  notes: { id: FlavourId; kind: 'no' | 'diff'; text: string }[];
}

const ESCAPES: Record<string, string> = {
  '\\d': 'a digit', '\\D': 'anything but a digit', '\\w': 'a word character (letter, digit or _)',
  '\\W': 'anything but a word character', '\\s': 'a space, tab or line break', '\\S': 'anything but white space',
  '\\b': 'a word boundary', '\\B': 'not a word boundary', '\\A': 'the start of the text', '\\z': 'the end of the text',
  '\\Z': 'the end of the text (before a final line break)', '\\n': 'a line break', '\\t': 'a tab', '\\r': 'a carriage return',
  '\\m': 'the start of a word (PostgreSQL)', '\\M': 'the end of a word (PostgreSQL)', '\\y': 'a word boundary (PostgreSQL)',
  '\\Y': 'not a word boundary (PostgreSQL)', '\\.': 'a dot', '\\R': 'any line break',
};

function quantifierWords(q: string): string {
  const lazy = q.endsWith('?') && q.length > 1 ? ', as few as possible' : '';
  const poss = q.endsWith('+') && q.length > 1 ? ', without giving any back' : '';
  const base = q.replace(/[?+]$/, (m) => (q.length > 1 ? '' : m));
  let w: string;
  if (base === '*') w = 'zero or more times';
  else if (base === '+') w = 'one or more times';
  else if (base === '?') w = 'optional';
  else {
    const m = /^\{(\d*)(,?)(\d*)\}$/.exec(base);
    if (!m) w = base;
    else if (!m[2]) w = `exactly ${m[1]} times`;
    else if (!m[3]) w = `${m[1] || 0} or more times`;
    else w = `${m[1] || 0} to ${m[3]} times`;
  }
  return (w + (lazy || poss || (base !== '?' ? ', as many as possible' : ''))).replace(/^optional, as many as possible$/, 'optional');
}

const GROUP_WORDS: Record<NonNullable<Token['group']>, string> = {
  capture: 'Group', named: 'Group', nonCapture: 'Group, not captured', lookahead: 'Only if followed by',
  negLookahead: 'Only if not followed by', lookbehind: 'Only if preceded by', negLookbehind: 'Only if not preceded by',
  atomic: 'Atomic group (no backtracking into it)', flags: 'Flags', other: 'Special group',
};

/** The pattern as rows in plain words, nested by group, with flavour notes. */
export function explain(pattern: string, ids: FlavourId[]): ExplainRow[] {
  const rows: ExplainRow[] = [];
  const tokens = tokenize(pattern);
  let depth = 0;
  let groupNo = 0;
  const notesFor = (text: string): ExplainRow['notes'] => {
    const out: ExplainRow['notes'] = [];
    for (const f of FEATURES) {
      if (!f.re.test(text)) continue;
      for (const id of ids) {
        const s = supportOf(f, id);
        if (s === 'y') continue;
        const label = flavourById(id)?.label ?? id;
        out.push({ id, kind: s === 'n' ? 'no' : 'diff', text: f.notes?.[id] ? `${label}: ${f.notes[id]}` : label });
      }
    }
    return out;
  };
  for (let k = 0; k < tokens.length; k++) {
    const t = tokens[k];
    const next = tokens[k + 1];
    const q = next?.kind === 'quantifier' ? ` (${quantifierWords(next.text)})` : '';
    let means = '';
    switch (t.kind) {
      case 'literal': means = `The text “${t.text}”`; break;
      case 'escape': means = ESCAPES[t.text] ?? (t.text.startsWith('\\p') ? `a character with the Unicode property ${t.text.slice(3, -1)}` : t.text.startsWith('\\P') ? `a character without the Unicode property ${t.text.slice(3, -1)}` : `the character ${t.text.slice(1)}`); break;
      case 'class': means = t.text.startsWith('[^') ? 'Any character except those listed' : 'One of the characters listed'; break;
      case 'anyChar': means = 'Any character (a line break too only with the s flag)'; break;
      case 'anchor': means = t.text === '^' ? 'The start of the text (of each line with m)' : 'The end of the text (of each line with m)'; break;
      case 'alternation': means = 'Or'; break;
      case 'backref': means = `The same text group ${t.text.replace(/^\\k?<?|>$/g, '')} matched`; break;
      case 'groupOpen': {
        if (t.group === 'capture' || t.group === 'named') groupNo++;
        means = t.group === 'named' ? `Group ${groupNo}, named “${t.name}”` : t.group === 'capture' ? `Group ${groupNo}` : GROUP_WORDS[t.group ?? 'other'];
        break;
      }
      case 'groupClose': means = ''; break;
      case 'quantifier': continue;
    }
    if (t.kind === 'groupClose') {
      depth = Math.max(0, depth - 1);
      if (q) rows.push({ text: `)${next!.text}`, depth, means: `… the group${q}`, notes: notesFor(next!.text) });
      continue;
    }
    rows.push({ text: t.text + (q ? next!.text : ''), depth, means: means + q, notes: notesFor(t.text + (q ? next!.text : '')) });
    if (t.kind === 'groupOpen' && !(t.group === 'flags' && t.text.endsWith(')'))) depth++;
  }
  return rows;
}

// ── Replacement syntax ───────────────────────────────────────────────────────

type Part = { lit: string } | { group: number } | { name: string };

/** A replacement as written in JavaScript: `$1`, `$<name>`, `$&`, `$$`. */
export function parseJsReplacement(tpl: string): Part[] {
  const parts: Part[] = [];
  let lit = '';
  const flush = () => {
    if (lit) parts.push({ lit });
    lit = '';
  };
  for (let i = 0; i < tpl.length; i++) {
    const c = tpl[i];
    if (c !== '$') {
      lit += c;
      continue;
    }
    const n = tpl[i + 1];
    if (n === '$') { lit += '$'; i++; }
    else if (n === '&') { flush(); parts.push({ group: 0 }); i++; }
    else if (n === '<') {
      const close = tpl.indexOf('>', i + 2);
      if (close > 0) { flush(); parts.push({ name: tpl.slice(i + 2, close) }); i = close; } else lit += c;
    } else if (n && /\d/.test(n)) {
      const two = tpl.slice(i + 1, i + 3);
      const num = /^\d\d$/.test(two) ? two : n;
      flush();
      parts.push({ group: Number(num) });
      i += num.length;
    } else lit += c;
  }
  flush();
  return parts;
}

export type ReplaceStyle = 'js' | 'rust' | 'pcre2' | 'python' | 'java' | 'dotnet' | 'perl' | 'icu' | 'sed' | 'postgres';

export function replaceStyleOf(id: FlavourId): ReplaceStyle {
  switch (id) {
    case 'js': return 'js';
    case 'rust': case 'go': return 'rust';
    case 'pcre2': return 'pcre2';
    case 'python': return 'python';
    case 'java': return 'java';
    case 'dotnet': return 'dotnet';
    case 'perl': return 'perl';
    case 'icu': return 'icu';
    case 'postgres': return 'postgres';
    default: return 'sed';
  }
}

/**
 * The same replacement in another flavour's syntax. `problem` says what can't
 * be said there (a named group in sed, a group above 9).
 */
export function translateReplacement(tpl: string, style: ReplaceStyle): { text: string; problem?: string } {
  if (style === 'js') return { text: tpl };
  const parts = parseJsReplacement(tpl);
  let problem: string | undefined;
  const esc = (s: string) => {
    switch (style) {
      case 'rust': case 'pcre2': case 'dotnet': return s.replace(/\$/g, '$$$$');
      case 'python': return s.replace(/\\/g, '\\\\');
      case 'java': return s.replace(/\\/g, '\\\\').replace(/\$/g, '\\$');
      case 'icu': return s.replace(/\\/g, '\\\\').replace(/\$/g, '\\$');
      case 'perl': return s.replace(/\\/g, '\\\\').replace(/\$(?=[\d{&+])/g, '\\$');
      case 'sed': return s.replace(/\\/g, '\\\\').replace(/&/g, '\\&');
      case 'postgres': return s.replace(/\\/g, '\\\\');
      default: return s;
    }
  };
  const ref = (p: { group: number } | { name: string }): string => {
    if ('name' in p) {
      switch (style) {
        case 'python': return `\\g<${p.name}>`;
        case 'perl': return `$+{${p.name}}`;
        case 'sed': case 'postgres':
          problem = 'no named groups: use the group’s number';
          return '';
        default: return `\${${p.name}}`;
      }
    }
    const n = p.group;
    switch (style) {
      case 'perl': return n === 0 ? '$&' : `\${${n}}`;
      case 'rust': case 'pcre2': case 'dotnet': return `\${${n}}`;
      case 'python': return `\\g<${n}>`;
      case 'java': case 'icu': return `$${n}`;
      case 'sed': case 'postgres':
        if (n === 0) return style === 'sed' ? '&' : '\\&';
        if (n > 9) problem = 'only groups 1 to 9 can be used';
        return `\\${n}`;
      default: return `$${n}`;
    }
  };
  const text = parts.map((p) => ('lit' in p ? esc(p.lit) : ref(p))).join('');
  return { text, problem };
}

// ── Copy as code ─────────────────────────────────────────────────────────────

export interface Flags {
  i: boolean;
  m: boolean;
  s: boolean;
  x: boolean;
  u: boolean;
}

export interface CodeLine {
  language: string;
  flavour: FlavourId;
  code: string;
  /** Why it can't be copied as is, or what was changed. */
  warning?: string;
}

const quoteSingleShell = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`;

/** Python and Perl name their groups (?P<n>…); the others (?<n>…). */
const toPythonGroups = (p: string) => p.replace(/\(\?<([A-Za-z_]\w*)>/g, '(?P<$1>').replace(/\\k<(\w+)>/g, '(?P=$1)');

export function copyAsCode(pattern: string, flags: Flags): CodeLine[] {
  const v = verdict(pattern, FLAVOURS.map((f) => f.id));
  const warn = (id: FlavourId) => (v[id].support === 'n' ? `may not work here: ${v[id].why.join('; ')}` : undefined);
  const inline = (set: string) => {
    const f = [...set].filter((c) => flags[c as keyof Flags]).join('');
    return f ? `(?${f})` : '';
  };
  const jsFlags = 'g' + (flags.i ? 'i' : '') + (flags.m ? 'm' : '') + (flags.s ? 's' : '') + (flags.u ? 'u' : '');
  const py = toPythonGroups(pattern);
  const pyFlags = [flags.i && 're.I', flags.m && 're.M', flags.s && 're.S', flags.x && 're.X'].filter(Boolean).join(' | ');
  const pyLit = !py.includes('"') && !/\\$/.test(py) ? `r"${py}"` : JSON.stringify(py);
  const javaStr = JSON.stringify(pattern);
  const javaFlags = [flags.i && 'Pattern.CASE_INSENSITIVE', flags.m && 'Pattern.MULTILINE', flags.s && 'Pattern.DOTALL', flags.x && 'Pattern.COMMENTS', flags.u && 'Pattern.UNICODE_CHARACTER_CLASS'].filter(Boolean).join(' | ');
  const csFlags = [flags.i && 'RegexOptions.IgnoreCase', flags.m && 'RegexOptions.Multiline', flags.s && 'RegexOptions.Singleline', flags.x && 'RegexOptions.IgnorePatternWhitespace'].filter(Boolean).join(' | ');
  const pgFlags = (flags.i ? 'i' : '') + (flags.x ? 'x' : '') + (flags.m && flags.s ? 'w' : flags.m ? 'n' : flags.s ? 's' : 'p');
  const rustRaw = pattern.includes('"#') ? JSON.stringify(inline('imsx') + pattern) : `r#"${inline('imsx')}${pattern}"#`;
  const rustNeedsFancy = /\(\?<?[=!]|\\[1-9]|\(\?>/.test(pattern);
  const swiftFlags = [flags.i && '.caseInsensitive', flags.m && '.anchorsMatchLines', flags.s && '.dotMatchesLineSeparators', flags.x && '.allowCommentsAndWhitespace'].filter(Boolean).join(', ');
  const grepE = pattern;
  return [
    { language: 'JavaScript', flavour: 'js', code: `/${pattern.replace(/(^|[^\\])\//g, '$1\\/')}/${jsFlags}`, warning: flags.x ? 'JavaScript has no x flag: remove the spaces and comments' : warn('js') },
    { language: 'Python', flavour: 'python', code: `re.compile(${pyLit}${pyFlags ? `, ${pyFlags}` : ''})`, warning: py !== pattern ? 'group names rewritten as (?P<…>)' : warn('python') },
    { language: 'Java', flavour: 'java', code: `Pattern.compile(${javaStr}${javaFlags ? `, ${javaFlags}` : ''})`, warning: warn('java') },
    { language: 'C# / .NET', flavour: 'dotnet', code: `new Regex(@"${pattern.replace(/"/g, '""')}"${csFlags ? `, ${csFlags}` : ''})`, warning: warn('dotnet') },
    { language: 'PowerShell', flavour: 'dotnet', code: `$text -match ${quoteSingleShell(inline('imsx') + pattern)}`, warning: warn('dotnet') },
    { language: 'PHP', flavour: 'pcre2', code: `preg_match_all('/${pattern.replace(/\//g, '\\/').replace(/'/g, "\\'")}/${(flags.i ? 'i' : '') + (flags.m ? 'm' : '') + (flags.s ? 's' : '') + (flags.x ? 'x' : '') + (flags.u ? 'u' : '')}', $text, $m)`, warning: warn('pcre2') },
    { language: 'Swift', flavour: 'icu', code: `try NSRegularExpression(pattern: ${JSON.stringify(pattern)}${swiftFlags ? `, options: [${swiftFlags}]` : ''})`, warning: warn('icu') },
    { language: 'PostgreSQL', flavour: 'postgres', code: `regexp_matches(col, ${quoteSingleShell(pattern).replace(/'\\''/g, "''")}, '${pgFlags}g')`, warning: warn('postgres') },
    { language: 'Go', flavour: 'go', code: pattern.includes('`') ? `regexp.MustCompile(${JSON.stringify(inline('ims') + pattern)})` : `regexp.MustCompile(\`${inline('ims')}${pattern}\`)`, warning: warn('go') },
    { language: 'Rust', flavour: 'rust', code: `${rustNeedsFancy ? 'fancy_regex' : 'regex'}::Regex::new(${rustRaw})`, warning: rustNeedsFancy ? 'needs the fancy-regex crate (lookaround or backreferences)' : warn('rust') },
    { language: 'Perl', flavour: 'perl', code: `$text =~ m{${pattern}}g${(flags.i ? 'i' : '') + (flags.m ? 'm' : '') + (flags.s ? 's' : '') + (flags.x ? 'x' : '')}`, warning: warn('perl') },
    { language: 'grep (Linux)', flavour: 'gnuEre', code: `grep -E${flags.i ? 'i' : ''} ${quoteSingleShell(grepE)} file`, warning: warn('gnuEre') ?? (flags.s || flags.x ? 'grep has no s or x mode' : undefined) },
    { language: 'grep -P (Linux)', flavour: 'pcre2', code: `grep -P${flags.i ? 'i' : ''} ${quoteSingleShell(inline('msx') + pattern)} file`, warning: warn('pcre2') },
    { language: 'grep (macOS)', flavour: 'bsdEre', code: `grep -E${flags.i ? 'i' : ''} ${quoteSingleShell(grepE)} file`, warning: warn('bsdEre') },
  ];
}
