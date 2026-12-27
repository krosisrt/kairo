/**
 * Transform and Convert tools: text in, text (or a card, or a new document)
 * out. Menus and the Tools palette list them from `TOOLS`.
 */
import type { Ctx, Output, Tool } from './types';
import { card, check, doc, fail, stem, text } from './types';
import { base64Alphabet, fromBase64, hexDump, randomInt, toBase64, toHex, utf8Bytes, utf8Text } from './bytes';
import { respaceJson, sortJsonKeys, validateJson } from '../jsonTools';
import { formatEpoch, isoLocal, isoUtc, parseDate, parseEpoch } from './time';
import { HASH_ALGOS, digest, type HashAlgo } from './hash';
import { csvToObjects, looksLikeCsv, objectsToRows, parseCsv, rowsToMarkdown, sniffDelimiter, toCsv } from './csv';
import { INSPECTORS, decodeBase64Text, decodeJwt, findAll, type Inspector } from './inspectors';
import { INVISIBLE_RE, cleanInvisibles } from './chars';
import { HELD_CLICK } from '../shortcuts';
import { fits, marked, markNumber, parseExact, stringifyExact, twiceNote, unmarked } from './exactJson';

// ── Helpers ──────────────────────────────────────────────────────────────────

function parseJson(input: string): { ok: true; value: unknown; twice: string[] } | { ok: false; message: string } {
  try {
    return { ok: true, ...parseExact(input) };
  } catch {
    const e = validateJson(input);
    return { ok: false, message: e ? `Not valid JSON: line ${e.line}, column ${e.col}: ${e.message}` : 'Not valid JSON' };
  }
}

const looksJson = (s: string) => /^\s*[[{]/.test(s) && /[\]}]\s*$/.test(s);
const indent = (ctx: Ctx) => Math.max(1, Math.min(8, ctx.tabSize || 2));

/** Apply `f` to each line, keeping each line's leading and trailing space. */
function perLine(input: string, f: (s: string) => string): string {
  return input.split('\n').map((l) => {
    const m = /^(\s*)(.*?)(\s*)$/s.exec(l)!;
    return m[2] ? m[1] + f(m[2]) + m[3] : l;
  }).join('\n');
}

/** Lines of a selection, minus a final empty one (kept and put back by `joinLines`). */
function splitLines(input: string): { lines: string[]; eol: string } {
  const eol = input.endsWith('\n') ? '\n' : '';
  return { lines: (eol ? input.slice(0, -1) : input).split('\n'), eol };
}
const joinLines = (lines: string[], eol: string) => lines.join('\n') + eol;

function words(s: string): string[] {
  return s
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
    .split(/[^A-Za-z0-9À-￿]+/)
    .filter(Boolean);
}
const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1).toLowerCase();

const HTML_ENT: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const HTML_NAMED: Record<string, string> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', copy: '©', reg: '®', hellip: '…',
  mdash: '—', ndash: '–', lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', euro: '€', middot: '·', times: '×',
};

const always = () => true;
const notEmpty = (s: string) => s.length > 0;

// ── Encode ───────────────────────────────────────────────────────────────────

const encodeTools: Tool[] = [
  {
    id: 'base64.decode', title: 'Base64 Decode', kind: 'transform', group: 'Encode', keywords: 'b64 atob',
    applies: (s) => !!base64Alphabet(s.trim()),
    detects: (s) => !!decodeBase64Text(s.trim()) && s.trim().length >= 8,
    run(s) {
      const bytes = fromBase64(s.trim());
      if (!bytes) return fail('Not valid Base64');
      const t = utf8Text(bytes);
      if (t === null) return fail('It decodes to binary data, not text: use Convert › Base64 to New Tab for a hex dump');
      return text(t);
    },
  },
  {
    id: 'base64.encode', title: 'Base64 Encode', kind: 'transform', group: 'Encode', keywords: 'b64 btoa',
    applies: notEmpty, run: (s) => text(toBase64(utf8Bytes(s))),
  },
  {
    id: 'base64url.encode', title: 'Base64url Encode', kind: 'transform', group: 'Encode', keywords: 'b64 url safe',
    applies: notEmpty, run: (s) => text(toBase64(utf8Bytes(s), true)),
  },
  {
    id: 'url.decode', title: 'URL Decode', kind: 'transform', group: 'Encode', keywords: 'percent unescape uri',
    applies: (s) => /%[0-9a-f]{2}|\+/i.test(s),
    detects: (s) => /%[0-9a-f]{2}/i.test(s),
    run(s) {
      try {
        return text(decodeURIComponent(s.replace(/\+/g, ' ')));
      } catch {
        return fail('Not valid URL encoding (a % not followed by two hex digits, or broken UTF-8)');
      }
    },
  },
  {
    id: 'url.encode', title: 'URL Encode', kind: 'transform', group: 'Encode', keywords: 'percent escape uri component',
    applies: notEmpty, run: (s) => text(encodeURIComponent(s)),
  },
  {
    id: 'html.encode', title: 'HTML Escape', kind: 'transform', group: 'Encode', keywords: 'entities',
    applies: (s) => /[&<>"']/.test(s), run: (s) => text(s.replace(/[&<>"']/g, (c) => HTML_ENT[c])),
  },
  {
    id: 'html.decode', title: 'HTML Unescape', kind: 'transform', group: 'Encode', keywords: 'entities',
    applies: (s) => /&(?:#\d+|#x[0-9a-f]+|[a-z]+);/i.test(s),
    detects: (s) => /&(?:#\d+|#x[0-9a-f]+|amp|lt|gt|quot);/i.test(s),
    run: (s) => text(s.replace(/&(#\d+|#x[0-9a-f]+|[a-z]+);/gi, (m, e: string) => {
      if (e[0] === '#') {
        const cp = e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
        return cp > 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : m;
      }
      return HTML_NAMED[e.toLowerCase()] ?? m;
    })),
  },
];

// ── JSON ─────────────────────────────────────────────────────────────────────

const jsonTools: Tool[] = [
  {
    // Any text, in any file: the selection, or the whole document. The panel marks the line.
    id: 'json.validate', title: 'Validate JSON', kind: 'inspect', group: 'JSON', keywords: 'check lint valid error syntax',
    wholeDoc: true, destination: 'marks the error',
    applies: (s) => s.trim().length > 0, detects: looksJson,
    run: (s) => {
      const e = validateJson(s);
      return e ? check(false, e.message, { line: e.line, col: e.col }) : check(true, 'Valid JSON');
    },
  },
  {
    id: 'json.format', title: 'Format JSON', kind: 'transform', group: 'JSON', keywords: 'pretty print indent beautify',
    wholeDoc: true,
    applies: looksJson, detects: (s) => looksJson(s) && !s.trim().includes('\n'),
    run(s, ctx) {
      const r = parseJson(s);
      return r.ok ? text(respaceJson(s, indent(ctx))) : fail(r.message);
    },
  },
  {
    id: 'json.minify', title: 'Minify JSON', kind: 'transform', group: 'JSON', keywords: 'compact one line',
    wholeDoc: true,
    applies: looksJson, detects: (s) => looksJson(s) && s.trim().includes('\n'),
    run(s) {
      const r = parseJson(s);
      return r.ok ? text(respaceJson(s, 0)) : fail(r.message);
    },
  },
  {
    id: 'json.sortKeys', title: 'Sort JSON Keys', kind: 'transform', group: 'JSON', keywords: 'order alphabetical',
    wholeDoc: true,
    applies: looksJson,
    run(s, ctx) {
      const r = parseJson(s);
      if (!r.ok) return fail(r.message);
      const oneLine = !s.trim().includes('\n');
      const sorted = sortJsonKeys(s);
      return text(oneLine ? sorted : respaceJson(sorted, indent(ctx)));
    },
  },
  {
    id: 'json.escape', title: 'Escape as JSON String', kind: 'transform', group: 'JSON', keywords: 'quote stringify',
    applies: notEmpty, run: (s) => text(JSON.stringify(s)),
  },
  {
    id: 'json.unescape', title: 'Unescape JSON String', kind: 'transform', group: 'JSON', keywords: 'unquote parse',
    applies: (s) => /\\["\\/bfnrtu]|^\s*".*"\s*$/s.test(s),
    detects: (s) => /^\s*".*\\.*"\s*$/s.test(s),
    run(s) {
      const t = s.trim();
      const quoted = t.length >= 2 && t.startsWith('"') && t.endsWith('"') ? t : `"${t}"`;
      try {
        const v = JSON.parse(quoted);
        return typeof v === 'string' ? text(v) : fail('Not a JSON string');
      } catch {
        return fail('Not a valid JSON string (an unescaped quote or a bad \\ escape)');
      }
    },
  },
];

// ── Time ─────────────────────────────────────────────────────────────────────

const timeTools: Tool[] = [
  {
    id: 'time.toIso', title: 'Epoch → ISO 8601', kind: 'transform', group: 'Time', keywords: 'unix timestamp date',
    applies: (s) => !!parseEpoch(s.trim()), detects: (s) => !!parseEpoch(s.trim()),
    run(s) {
      const e = parseEpoch(s.trim());
      return e ? text(isoUtc(e.ms)) : fail('Not a Unix time between 1990 and 2100');
    },
  },
  {
    id: 'time.toIsoLocal', title: 'Epoch → ISO 8601 (Local)', kind: 'transform', group: 'Time', keywords: 'unix timestamp date zone',
    applies: (s) => !!parseEpoch(s.trim()),
    run(s, ctx) {
      const e = parseEpoch(s.trim());
      return e ? text(isoLocal(e.ms, ctx.tz)) : fail('Not a Unix time between 1990 and 2100');
    },
  },
  {
    id: 'time.toEpochSeconds', title: 'Date → Unix Seconds', kind: 'transform', group: 'Time', keywords: 'unix timestamp date',
    applies: (s, ctx) => !!parseDate(s.trim(), ctx.tz),
    run(s, ctx) {
      const d = parseDate(s.trim(), ctx.tz);
      return d ? text(String(Math.floor(d.ms / 1000))) : fail('Not a date in ISO 8601, RFC 2822 or web-server log form');
    },
  },
  {
    id: 'time.toEpochMs', title: 'Date → Unix Milliseconds', kind: 'transform', group: 'Time', keywords: 'unix timestamp date',
    applies: (s, ctx) => !!parseDate(s.trim(), ctx.tz),
    run(s, ctx) {
      const d = parseDate(s.trim(), ctx.tz);
      return d ? text(String(d.ms)) : fail('Not a date in ISO 8601, RFC 2822 or web-server log form');
    },
  },
  {
    id: 'time.dateToIso', title: 'Date → ISO 8601 (UTC)', kind: 'transform', group: 'Time', keywords: 'rfc 2822 normalise',
    applies: (s, ctx) => !!parseDate(s.trim(), ctx.tz),
    run(s, ctx) {
      const d = parseDate(s.trim(), ctx.tz);
      return d ? text(isoUtc(d.ms)) : fail('Not a date in ISO 8601, RFC 2822 or web-server log form');
    },
  },
  {
    id: 'time.toEpoch', title: 'ISO 8601 → Epoch', kind: 'transform', group: 'Time', keywords: 'unix timestamp date seconds',
    applies: (s, ctx) => !!parseDate(s.trim(), ctx.tz), detects: (s, ctx) => !!parseDate(s.trim(), ctx.tz),
    run(s, ctx) {
      const d = parseDate(s.trim(), ctx.tz);
      if (!d) return fail('Not a date in ISO 8601, RFC 2822 or web-server log form');
      // Keep the precision written: milliseconds only when the date has them.
      return text(d.ms % 1000 ? String(d.ms) : formatEpoch(d.ms, 's'));
    },
  },
];

// ── Case ─────────────────────────────────────────────────────────────────────

function caseTool(id: string, title: string, f: (s: string) => string, applies = (s: string) => /[A-Za-z]/.test(s)): Tool {
  return { id: `case.${id}`, title, kind: 'transform', group: 'Case', keywords: 'case convert identifier', applies, run: (s) => text(f(s)) };
}
const byWords = (f: (w: string[]) => string) => (s: string) => perLine(s, (l) => f(words(l)));

const caseTools: Tool[] = [
  caseTool('camel', 'camelCase', byWords((w) => w.map((x, i) => (i ? cap(x) : x.toLowerCase())).join(''))),
  caseTool('pascal', 'PascalCase', byWords((w) => w.map(cap).join(''))),
  caseTool('snake', 'snake_case', byWords((w) => w.map((x) => x.toLowerCase()).join('_'))),
  caseTool('constant', 'CONSTANT_CASE', byWords((w) => w.map((x) => x.toUpperCase()).join('_'))),
  caseTool('kebab', 'kebab-case', byWords((w) => w.map((x) => x.toLowerCase()).join('-'))),
  caseTool('title', 'Title Case', byWords((w) => w.map(cap).join(' '))),
  caseTool('upper', 'UPPERCASE', (s) => s.toUpperCase(), (s) => /[a-z]/.test(s)),
  caseTool('lower', 'lowercase', (s) => s.toLowerCase(), (s) => /[A-Z]/.test(s)),
];

// ── Lines ────────────────────────────────────────────────────────────────────

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
/** More than one line (a final newline doesn't count), without copying a large text. */
const multiLine = (s: string) => {
  const i = s.indexOf('\n');
  return i >= 0 && i < s.length - 1;
};

function linesTool(id: string, title: string, f: (lines: string[]) => string[], keywords = ''): Tool {
  return {
    id: `lines.${id}`, title, kind: 'transform', group: 'Lines', keywords: `lines ${keywords}`, lines: true, wholeDoc: true,
    applies: multiLine,
    run: (s) => {
      const { lines, eol } = splitLines(s);
      return text(joinLines(f(lines), eol));
    },
  };
}

const lineTools: Tool[] = [
  linesTool('sort', 'Sort Lines', (l) => [...l].sort((a, b) => collator.compare(a, b)), 'alphabetical natural'),
  linesTool('sortDesc', 'Sort Lines Descending', (l) => [...l].sort((a, b) => collator.compare(b, a)), 'reverse z-a'),
  linesTool('sortLength', 'Sort Lines by Length', (l) => [...l].sort((a, b) => a.length - b.length), 'short long'),
  linesTool('reverse', 'Reverse Lines', (l) => [...l].reverse(), 'flip order'),
  linesTool('unique', 'Remove Duplicate Lines', (l) => [...new Set(l)], 'dedupe unique distinct'),
  linesTool('shuffle', 'Shuffle Lines', (l) => {
    const a = [...l];
    for (let i = a.length - 1; i > 0; i--) {
      const j = randomInt(i + 1);
      [a[i], a[j]] = [a[j], a[i]];
    }
    return a;
  }, 'random'),
  linesTool('trim', 'Trim Trailing Whitespace', (l) => l.map((x) => x.replace(/\s+$/, '')), 'spaces strip'),
  linesTool('dropEmpty', 'Remove Empty Lines', (l) => l.filter((x) => x.trim() !== ''), 'blank'),
  {
    id: 'text.cleanInvisibles', title: 'Remove Invisible Characters', kind: 'transform', group: 'Lines', wholeDoc: true,
    keywords: 'zero width space nbsp bom bidi control hidden unicode clean',
    applies: (s) => INVISIBLE_RE.test(s), detects: (s) => INVISIBLE_RE.test(s),
    run: (s) => text(cleanInvisibles(s)),
  },
];

// ── Hash (a card: the digest is looked at or copied, not put in place of the text) ──

const hashTools: Tool[] = HASH_ALGOS.map((algo: HashAlgo): Tool => ({
  id: `hash.${algo.toLowerCase().replace('-', '')}`, title: `${algo} Hash`, kind: 'inspect', group: 'Hash',
  keywords: 'digest checksum hash',
  applies: notEmpty,
  async run(s: string): Promise<Output> {
    const d = await digest(algo, s);
    return card({
      id: 'hash', title: `${algo} of the selection`,
      badges: [{ text: `${utf8Bytes(s).length} bytes of UTF-8` }],
      sections: [{ facts: [
        { label: 'Hex', value: toHex(d) },
        { label: 'Base64', value: toBase64(d) },
      ] }],
      warning: algo === 'MD5' || algo === 'SHA-1' ? `${algo} is broken for security: fine for checksums only` : undefined,
    });
  },
}));

// ── Convert (to a new tab) ───────────────────────────────────────────────────

async function yaml() {
  return import('js-yaml');
}

const convertTools: Tool[] = [
  {
    id: 'convert.jsonToYaml', title: 'JSON → YAML', kind: 'convert', group: 'Convert', keywords: 'yml', wholeDoc: true,
    applies: looksJson, detects: (_s, ctx) => ctx.lang === 'json',
    async run(s, ctx) {
      const r = parseJson(s);
      if (!r.ok) return fail(r.message);
      const y = await yaml();
      return doc({
        name: `${stem(ctx.fileName)}.yaml`,
        text: unmarked(y.dump(marked(r.value), { indent: indent(ctx), lineWidth: -1, noRefs: true })),
        note: `From ${ctx.fileName || 'the selection'} · JSON → YAML${twiceNote(r.twice)}`,
      });
    },
  },
  {
    id: 'convert.yamlToJson', title: 'YAML → JSON', kind: 'convert', group: 'Convert', keywords: 'yml', wholeDoc: true,
    applies: (s) => /^\s*[\w"'-][^\n]*:|^\s*- /m.test(s), detects: (_s, ctx) => ctx.lang === 'yaml',
    async run(s, ctx) {
      const y = await yaml();
      let docs: unknown[];
      try {
        // A long number is read as a word, and written without its quotes.
        const long = (tag: typeof y.intCoreTag) => ({
          ...tag,
          resolve: (source: string, explicit: boolean, name: string) => {
            const v = tag.resolve(source, explicit, name);
            return /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][-+]?\d+)?$/.test(source) && !fits(source) ? markNumber(source) : v;
          },
        });
        docs = y.loadAll(s, { schema: y.CORE_SCHEMA.withTags(long(y.intCoreTag), long(y.floatCoreTag)) });
      } catch (e) {
        return fail(`Not valid YAML: ${(e as Error).message.split('\n')[0]}`);
      }
      const value = docs.length === 1 ? docs[0] : docs;
      return doc({
        name: `${stem(ctx.fileName)}.json`,
        text: stringifyExact(value, indent(ctx)) + '\n',
        note: `From ${ctx.fileName || 'the selection'} · YAML → JSON${docs.length > 1 ? ` (${docs.length} documents, as an array)` : ''}`,
      });
    },
  },
  {
    id: 'convert.csvToJson', title: 'CSV → JSON', kind: 'convert', group: 'Convert', keywords: 'tsv table', wholeDoc: true,
    applies: looksLikeCsv, detects: (s, ctx) => /\.(csv|tsv)$/i.test(ctx.fileName) && looksLikeCsv(s),
    run(s, ctx) {
      const objs = csvToObjects(s);
      return doc({
        name: `${stem(ctx.fileName)}.json`,
        text: stringifyExact(objs, indent(ctx)) + '\n',
        note: `From ${ctx.fileName || 'the selection'} · CSV → JSON · ${objs.length} rows`,
      });
    },
  },
  {
    id: 'convert.csvToMarkdown', title: 'CSV → Markdown Table', kind: 'convert', group: 'Convert', keywords: 'tsv table md', wholeDoc: true,
    applies: looksLikeCsv, detects: (s, ctx) => /\.(csv|tsv)$/i.test(ctx.fileName) && looksLikeCsv(s),
    run(s, ctx) {
      const rows = parseCsv(s, sniffDelimiter(s));
      return doc({ name: `${stem(ctx.fileName)}.md`, text: rowsToMarkdown(rows), note: `From ${ctx.fileName || 'the selection'} · CSV → Markdown · ${rows.length - 1} rows` });
    },
  },
  {
    id: 'convert.jsonToCsv', title: 'JSON → CSV', kind: 'convert', group: 'Convert', keywords: 'table spreadsheet', wholeDoc: true,
    applies: (s) => /^\s*\[/.test(s) || looksJson(s),
    run(s, ctx) {
      const r = parseJson(s);
      if (!r.ok) return fail(r.message);
      const rows = objectsToRows(r.value);
      return doc({ name: `${stem(ctx.fileName)}.csv`, text: toCsv(rows), note: `From ${ctx.fileName || 'the selection'} · JSON → CSV · ${rows.length - 1} rows${twiceNote(r.twice)}` });
    },
  },
  {
    id: 'convert.jwt', title: 'JWT → New Tab', kind: 'convert', group: 'Convert', keywords: 'token decode',
    applies: (s) => !!decodeJwt(s.trim()), detects: (s) => !!decodeJwt(s.trim()),
    run(s, ctx) {
      const t = decodeJwt(s.trim());
      if (!t) return fail('Not a JWT');
      return doc({
        name: `${stem(ctx.fileName)}-jwt.json`,
        text: stringifyExact({ header: t.header, payload: t.payload }, indent(ctx)) + '\n',
        note: 'JWT header and payload, decoded · signature not checked',
      });
    },
  },
  {
    id: 'convert.base64', title: 'Base64 → New Tab', kind: 'convert', group: 'Convert', keywords: 'decode binary hex dump b64',
    applies: (s) => !!base64Alphabet(s.trim()),
    run(s, ctx) {
      const bytes = fromBase64(s.trim());
      if (!bytes) return fail('Not valid Base64');
      const t = decodeBase64Text(s.trim());
      if (t) {
        const pretty = t.json !== undefined ? stringifyExact(t.json, indent(ctx)) : t.text;
        return doc({ name: `${stem(ctx.fileName)}-decoded.${t.json !== undefined ? 'json' : 'txt'}`, text: pretty + '\n', note: `Base64, decoded · ${bytes.length} bytes` });
      }
      return doc({ name: `${stem(ctx.fileName)}-decoded.hex.txt`, text: hexDump(bytes) + '\n', note: `Base64, decoded · ${bytes.length} bytes of binary data` });
    },
  },
];

// ── Extract matches ──────────────────────────────────────────────────────────

/** Where a source document lives, for the "path:line" references in an extract. */
export interface ExtractSource {
  path: string | null;
}

/** "IPv4 address" → "IPv4 addresses". */
function plural(title: string): string {
  if (/address$/.test(title)) return title + 'es';
  if (/s$/.test(title)) return title;
  return title + 's';
}

export function extract(ins: Inspector, input: string, ctx: Ctx, source: ExtractSource = { path: null }): Output {
  const lineStarts = [0];
  for (let i = input.indexOf('\n'); i >= 0; i = input.indexOf('\n', i + 1)) lineStarts.push(i + 1);
  const lineOf = (pos: number) => {
    let lo = 0, hi = lineStarts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (lineStarts[mid] <= pos) lo = mid;
      else hi = mid - 1;
    }
    return lo + 1;
  };
  const counts = new Map<string, { n: number; line: number }>();
  let total = 0;
  for (const m of findAll(ins, input, ctx)) {
    total++;
    const c = counts.get(m.text);
    if (c) c.n++;
    else counts.set(m.text, { n: 1, line: lineOf(m.from) });
    if (total > 1_000_000) break;
  }
  if (!total) return fail(`No ${plural(ins.title)} found`);
  const rows = [...counts.entries()].sort((a, b) => b[1].n - a[1].n || a[1].line - b[1].line);
  const width = String(rows[0][1].n).length;
  const valWidth = Math.min(60, Math.max(...rows.map(([v]) => v.length)));
  const where = source.path ?? ctx.fileName;
  const lines = rows.map(([v, { n, line }]) =>
    `${String(n).padStart(width)}  ${v.padEnd(valWidth)}  ${where ? `${where}:${line}` : `line ${line}`}`);
  const name = ctx.fileName || 'selection';
  return doc({
    name: `${stem(ctx.fileName)}-${ins.id}.txt`,
    text: lines.join('\n') + '\n',
    note: `${total} match${total === 1 ? '' : 'es'} · ${rows.length} distinct · ${plural(ins.title)} in ${name} · ${HELD_CLICK} a reference to go to its first match`,
  });
}

export const EXTRACTORS = INSPECTORS.filter((i) => i.extract);

const extractTools: Tool[] = EXTRACTORS.map((ins): Tool => ({
  id: `extract.${ins.id}`, title: `Extract ${plural(ins.title)}`, kind: 'convert', group: 'Extract',
  keywords: `extract find all list count ${ins.title}`, wholeDoc: true,
  applies: always,
  run: (s: string, ctx: Ctx) => extract(ins, s, ctx),
}));

// ── All of them ──────────────────────────────────────────────────────────────

export const TOOLS: Tool[] = [
  ...encodeTools, ...jsonTools, ...timeTools, ...caseTools, ...lineTools, ...hashTools, ...convertTools, ...extractTools,
];

export function toolById(id: string): Tool | undefined {
  return TOOLS.find((t) => t.id === id);
}

/** Groups in menu order. */
export const TRANSFORM_GROUPS = ['Encode', 'JSON', 'Time', 'Case', 'Lines', 'Hash'];
export const CONVERT_GROUPS = ['Convert', 'Extract'];

export interface Listed {
  tool: Tool;
  enabled: boolean;
  detected: boolean;
}

/** The tools of some groups for this input: detected ones flagged, the rest enabled or not. */
export function listTools(input: string, ctx: Ctx, groups?: string[]): Listed[] {
  return TOOLS.filter((t) => !groups || groups.includes(t.group)).map((tool) => {
    let enabled = false, detected = false;
    try {
      enabled = input.length > 0 && tool.applies(input, ctx);
      detected = enabled && !!tool.detects?.(input, ctx);
    } catch {
      // treat as not applicable
    }
    return { tool, enabled, detected };
  });
}

/** Run a tool, turning a thrown error into a message. */
export async function runTool(tool: Tool, input: string, ctx: Ctx): Promise<Output> {
  try {
    return await tool.run(input, ctx);
  } catch (e) {
    return fail(e instanceof Error ? e.message : String(e));
  }
}
