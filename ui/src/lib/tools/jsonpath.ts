/**
 * A small JSONPath: `$`, `.key`, `['key']`, `[0]`, `[-1]`, `[*]`, `.*`,
 * `..key` (anywhere below), `[0,2]`, `['a','b']` and slices `[1:3]`.
 * No filter expressions — enough to pull values out of an API response.
 */
import { LongNumber } from './exactJson';

type Step =
  | { t: 'key'; keys: string[] }
  | { t: 'index'; idx: number[] }
  | { t: 'slice'; start?: number; end?: number; step?: number }
  | { t: 'all' }
  | { t: 'deep'; key: string | null };

export class JsonPathError extends Error {}

export function parsePath(path: string): Step[] {
  let s = path.trim();
  if (!s.startsWith('$')) s = s.startsWith('.') || s.startsWith('[') ? '$' + s : '$.' + s;
  const steps: Step[] = [];
  let i = 1;
  const ident = () => {
    const m = /^[A-Za-z_$][\w$-]*/.exec(s.slice(i));
    if (!m) throw new JsonPathError(`Expected a name at column ${i + 1}`);
    i += m[0].length;
    return m[0];
  };
  while (i < s.length) {
    if (s.startsWith('..', i)) {
      i += 2;
      if (s[i] === '*') { i++; steps.push({ t: 'deep', key: null }); }
      else if (s[i] === '[') steps.push({ t: 'deep', key: null });
      else steps.push({ t: 'deep', key: ident() });
    } else if (s[i] === '.') {
      i++;
      if (s[i] === '*') { i++; steps.push({ t: 'all' }); }
      else steps.push({ t: 'key', keys: [ident()] });
    } else if (s[i] === '[') {
      const end = findClose(s, i);
      const inner = s.slice(i + 1, end).trim();
      i = end + 1;
      if (inner === '*') steps.push({ t: 'all' });
      else if (/^-?\d*:-?\d*(?::-?\d+)?$/.test(inner)) {
        const [a, b, c] = inner.split(':').map((x) => (x === '' ? undefined : Number(x)));
        steps.push({ t: 'slice', start: a, end: b, step: c });
      } else if (/^-?\d+(\s*,\s*-?\d+)*$/.test(inner)) {
        steps.push({ t: 'index', idx: inner.split(',').map((x) => Number(x.trim())) });
      } else {
        const keys = [...inner.matchAll(/'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)"/g)].map((m) => (m[1] ?? m[2]).replace(/\\(.)/g, '$1'));
        if (!keys.length) throw new JsonPathError(`Can't read [${inner}]: use 'name', a number, * or a slice`);
        steps.push({ t: 'key', keys });
      }
    } else if (/\s/.test(s[i])) {
      i++;
    } else {
      throw new JsonPathError(`Unexpected “${s[i]}” at column ${i + 1}`);
    }
  }
  return steps;
}

function findClose(s: string, open: number): number {
  let q: string | null = null;
  for (let i = open + 1; i < s.length; i++) {
    const c = s[i];
    if (q) {
      if (c === '\\') i++;
      else if (c === q) q = null;
    } else if (c === "'" || c === '"') q = c;
    else if (c === ']') return i;
  }
  throw new JsonPathError('Missing ]');
}

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v) && !(v instanceof LongNumber);

function children(v: unknown): unknown[] {
  if (Array.isArray(v)) return v;
  if (isObj(v)) return Object.values(v);
  return [];
}

function descendants(v: unknown, out: unknown[] = []): unknown[] {
  out.push(v);
  for (const c of children(v)) descendants(c, out);
  return out;
}

export function queryJson(data: unknown, path: string): unknown[] {
  let cur: unknown[] = [data];
  for (const step of parsePath(path)) {
    const next: unknown[] = [];
    for (const v of cur) {
      switch (step.t) {
        case 'key':
          if (isObj(v)) for (const k of step.keys) if (k in v) next.push(v[k]);
          break;
        case 'index':
          if (Array.isArray(v)) for (const n of step.idx) {
            const j = n < 0 ? v.length + n : n;
            if (j >= 0 && j < v.length) next.push(v[j]);
          }
          break;
        case 'slice':
          if (Array.isArray(v)) {
            const len = v.length;
            const st = step.step ?? 1;
            if (st <= 0) throw new JsonPathError('A slice step must be positive');
            const norm = (x: number | undefined, d: number) => (x === undefined ? d : x < 0 ? Math.max(0, len + x) : Math.min(len, x));
            for (let j = norm(step.start, 0); j < norm(step.end, len); j += st) next.push(v[j]);
          }
          break;
        case 'all':
          next.push(...children(v));
          break;
        case 'deep':
          for (const d of descendants(v)) {
            if (step.key === null) next.push(...children(d));
            else if (isObj(d) && step.key in d) next.push(d[step.key]);
          }
          break;
      }
    }
    cur = next;
  }
  return cur;
}
