/** CSV / TSV (RFC 4180: quoted fields, doubled quotes, newlines inside quotes). */
import { fits, LongNumber, stringifyExact } from './exactJson';

export type Delimiter = ',' | '\t' | ';' | '|';

/** The delimiter that splits the first lines most consistently. */
export function sniffDelimiter(text: string): Delimiter {
  const lines = text.split(/\r?\n/).filter((l) => l.trim()).slice(0, 10);
  let best: Delimiter = ',';
  let bestScore = -1;
  for (const d of [',', '\t', ';', '|'] as Delimiter[]) {
    const counts = lines.map((l) => parseCsv(l, d)[0]?.length ?? 0);
    if (!counts.length || counts[0] < 2) continue;
    const same = counts.filter((c) => c === counts[0]).length;
    const score = same * 100 + counts[0];
    if (score > bestScore) {
      bestScore = score;
      best = d;
    }
  }
  return best;
}

export function parseCsv(text: string, delim: Delimiter = ','): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;
  let i = 0;
  const n = text.length;
  while (i < n) {
    const c = text[i];
    if (quoted) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        quoted = false;
        i++;
        continue;
      }
      field += c;
      i++;
      continue;
    }
    if (c === '"' && field === '') {
      quoted = true;
      i++;
    } else if (c === delim) {
      row.push(field);
      field = '';
      i++;
    } else if (c === '\n' || c === '\r') {
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
      i += c === '\r' && text[i + 1] === '\n' ? 2 : 1;
    } else {
      field += c;
      i++;
    }
  }
  if (field !== '' || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows.filter((r) => !(r.length === 1 && r[0] === ''));
}

/** Whether the text reads as a table: two or more rows with the same number of fields (≥ 2). */
export function looksLikeCsv(text: string): boolean {
  const d = sniffDelimiter(text);
  const rows = parseCsv(text.slice(0, 20_000), d);
  if (rows.length < 2 || rows[0].length < 2) return false;
  const width = rows[0].length;
  const sample = rows.slice(0, 20);
  return sample.filter((r) => r.length === width).length >= Math.max(2, sample.length * 0.8);
}

function quote(v: string, delim: string): string {
  return /["\r\n]/.test(v) || v.includes(delim) || /^\s|\s$/.test(v) ? `"${v.replace(/"/g, '""')}"` : v;
}

export function toCsv(rows: string[][], delim: Delimiter = ','): string {
  return rows.map((r) => r.map((v) => quote(v, delim)).join(delim)).join('\n') + '\n';
}

/** A number or boolean when the cell is plainly one; text otherwise ("007" stays text). */
function typed(v: string): unknown {
  if (/^-?(?:0|[1-9]\d{0,14})(?:\.\d+)?$/.test(v)) return fits(v) || v.replace(/\D/g, '').length <= 15 ? Number(v) : new LongNumber(v);
  if (v === 'true' || v === 'false') return v === 'true';
  if (v === '') return null;
  return v;
}

/** Rows with a header → an array of objects. Duplicate or empty headers get a suffix. */
export function csvToObjects(text: string): Record<string, unknown>[] {
  const d = sniffDelimiter(text);
  const rows = parseCsv(text, d);
  if (!rows.length) return [];
  const seen = new Map<string, number>();
  const header = rows[0].map((h, i) => {
    const base = h.trim() || `column${i + 1}`;
    const k = seen.get(base) ?? 0;
    seen.set(base, k + 1);
    return k ? `${base}_${k + 1}` : base;
  });
  return rows.slice(1).map((r) => Object.fromEntries(header.map((h, i) => [h, typed(r[i] ?? '')])));
}

/** Nested objects become dotted keys ("db.host"); arrays and the rest become JSON text. */
function flatten(v: unknown, prefix: string, out: Record<string, string>): void {
  if (v && typeof v === 'object' && !Array.isArray(v) && !(v instanceof LongNumber)) {
    for (const [k, x] of Object.entries(v)) flatten(x, prefix ? `${prefix}.${k}` : k, out);
  } else {
    out[prefix] = v === null || v === undefined ? '' : typeof v === 'string' ? v : stringifyExact(v);
  }
}

/** An array of objects (or one object) → rows with a header of every key seen; no more than `maxCells`. */
export function objectsToRows(data: unknown, maxCells = Infinity): string[][] {
  const list = Array.isArray(data) ? data : [data];
  const flat = list.map((item) => {
    const out: Record<string, string> = {};
    if (item && typeof item === 'object' && !Array.isArray(item) && !(item instanceof LongNumber)) flatten(item, '', out);
    else out.value = typeof item === 'string' ? item : stringifyExact(item);
    return out;
  });
  const seen = new Set<string>();
  for (const f of flat) for (const k of Object.keys(f)) seen.add(k);
  const keys = [...seen];
  if (keys.length * flat.length > maxCells) throw new RangeError('Too many cells');
  return [keys, ...flat.map((f) => keys.map((k) => f[k] ?? ''))];
}

export function rowsToMarkdown(rows: string[][]): string {
  if (!rows.length) return '';
  const width = Math.max(...rows.map((r) => r.length));
  const cell = (v: string) => v.replace(/\|/g, '\\|').replace(/\r?\n/g, '<br>');
  const pad = (r: string[]) => Array.from({ length: width }, (_, i) => cell(r[i] ?? ''));
  const lines = [`| ${pad(rows[0]).join(' | ')} |`, `|${' --- |'.repeat(width)}`];
  for (const r of rows.slice(1)) lines.push(`| ${pad(r).join(' | ')} |`);
  return lines.join('\n') + '\n';
}
