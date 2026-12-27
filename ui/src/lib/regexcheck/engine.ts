/**
 * Running a check: the JavaScript engine here (in a Web Worker, so a runaway
 * pattern does not hold the window), every other flavour in the backend
 * (`regex_check`), merged into one list of results.
 */
import { invoke } from '@tauri-apps/api/core';
import { askBeside, BUSY } from '$lib/tools/beside';
import type { BackendEngine, Flags, FlavourId } from './flavours';
import { flavourById, replaceStyleOf, translateReplacement } from './flavours';
import { runJs, type EngineResult, type JsRequest, type Span } from './jsRun';

export * from './jsRun';

export interface FlavourResult extends EngineResult {
  flavour: FlavourId;
}

/** Run the JavaScript engine off the main thread; give it up after `timeoutMs` (see beside.ts). */
export async function runJsInWorker(req: JsRequest, timeoutMs: number): Promise<EngineResult> {
  if (typeof Worker === 'undefined') return runJs(req);
  const started = performance.now();
  const a = await askBeside<EngineResult>(() => new Worker(new URL('./jsWorker.ts', import.meta.url), { type: 'module' }), req, timeoutMs).result;
  if ('done' in a) return a.done;
  const ms = performance.now() - started;
  return {
    engine: 'js', version: 'JavaScript (this app’s engine)', matches: [], total: 0, more: false, replaced: null,
    outcome: 'error' in a ? { kind: 'failed', message: a.error }
      : { kind: 'stopped', afterMs: Math.round(ms), reason: 'busy' in a ? BUSY : `still running after ${timeoutMs} ms; the search was stopped` },
    elapsedUs: Math.round(ms * 1000),
  };
}

export interface CheckOptions {
  pattern: string;
  flags: Flags;
  text: string;
  /** The replacement as written in JavaScript; null for none. */
  replace: string | null;
  flavours: FlavourId[];
  /** Paths chosen in Settings, by backend engine. */
  paths?: Partial<Record<BackendEngine, string>>;
  timeoutMs?: number;
}

/** Languages run as programs: one that is started or built first can take seconds. */
const PROGRAMS: BackendEngine[] = ['perl', 'java', 'dotnet'];

/**
 * Every flavour asked for, in the order asked. While a program is still at it, `early` gets what the
 * others found.
 */
export async function runCheck(o: CheckOptions, early?: (r: FlavourResult[]) => void): Promise<FlavourResult[]> {
  const timeoutMs = o.timeoutMs ?? 250;
  const backend: { flavour: FlavourId; engine: BackendEngine }[] = [];
  let wantJs = false;
  for (const id of o.flavours) {
    const f = flavourById(id);
    if (!f) continue;
    if (f.engine === 'js') wantJs = true;
    else backend.push({ flavour: id, engine: f.engine });
  }
  const replace: Partial<Record<BackendEngine, string>> = {};
  if (o.replace !== null) {
    for (const b of backend) replace[b.engine] = translateReplacement(o.replace, replaceStyleOf(b.flavour)).text;
  }
  const engines = [...new Set(backend.map((b) => b.engine))];
  const run = (some: BackendEngine[]) => (some.length
    ? invoke<EngineResult[]>('regex_check', {
        request: { pattern: o.pattern, flags: o.flags, text: o.text, replace, engines: some, timeoutMs, paths: o.paths ?? {} },
      }).catch((e): EngineResult[] => some.map((engine) => ({
        engine, version: '', outcome: { kind: 'failed', message: String(e) }, matches: [], total: 0, more: false, replaced: null, elapsedUs: 0,
      })))
    : Promise.resolve([] as EngineResult[]));
  const inOrder = (all: EngineResult[]) => {
    const byEngine = new Map(all.map((r) => [r.engine, r]));
    return o.flavours.flatMap((id): FlavourResult[] => {
      const r = byEngine.get(flavourById(id)?.engine ?? '');
      return r ? [{ ...r, flavour: id }] : [];
    });
  };
  const js = wantJs ? runJsInWorker({ pattern: o.pattern, flags: o.flags, text: o.text, replace: o.replace }, timeoutMs).then((r) => [r]) : Promise.resolve([]);
  const own = Promise.all([js, run(engines.filter((e) => !PROGRAMS.includes(e)))]).then((r) => r.flat());
  const programs = run(engines.filter((e) => PROGRAMS.includes(e)));
  // Within a second nobody waits: the results come at once, not in two steps.
  let done = false;
  const timer = early && setTimeout(() => void own.then((r) => { if (!done) early(inOrder(r)); }), 1000);
  const all = (await Promise.all([own, programs])).flat();
  done = true;
  clearTimeout(timer);
  return inOrder(all);
}

export interface Detected {
  engine: BackendEngine;
  found: boolean;
  path: string | null;
  version: string | null;
  note: string;
}

export const detectEngines = (paths: Partial<Record<BackendEngine, string>>): Promise<Detected[]> =>
  invoke<Detected[]>('regex_engines', { paths });

// ── Comparing results ────────────────────────────────────────────────────────

/** A short key for a result's matches, to tell which flavours agree. */
export function matchKey(r: EngineResult): string {
  if (r.outcome.kind !== 'matched') return `!${r.outcome.kind}`;
  return `${r.total}:` + r.matches.map((m) => `${m.span.start}-${m.span.end}`).join(',');
}

export interface Summary {
  agree: boolean;
  /** One sentence per group of flavours that behaved alike. */
  lines: string[];
}

const listNames = (ids: FlavourId[]) => {
  const n = ids.map((i) => flavourById(i)?.label ?? i);
  return n.length <= 1 ? n.join('') : `${n.slice(0, -1).join(', ')} and ${n.at(-1)}`;
};

export function summarize(results: FlavourResult[]): Summary {
  const groups = new Map<string, FlavourResult[]>();
  for (const r of results) {
    if (r.outcome.kind === 'notInstalled') continue;
    const k = matchKey(r);
    groups.set(k, [...(groups.get(k) ?? []), r]);
  }
  const lines: string[] = [];
  const sorted = [...groups.values()].sort((a, b) => b.length - a.length);
  for (const g of sorted) {
    const who = listNames(g.map((r) => r.flavour));
    const o = g[0].outcome;
    const verb = g.length === 1 ? 's' : '';
    if (o.kind === 'matched') {
      lines.push(g[0].total
        ? `${who} find${verb} ${g[0].total}${g[0].more ? '+' : ''} match${g[0].total === 1 ? '' : 'es'}${sorted.length > 1 && sorted.filter((x) => x[0].outcome.kind === 'matched').length > 1 ? ' (at different places from the others)' : ''}.`
        : `${who} find${verb} no match.`);
    } else if (o.kind === 'rejected') lines.push(`${who} reject${verb} the pattern.`);
    else if (o.kind === 'stopped') lines.push(`${who} ran out of time.`);
    else if (o.kind === 'failed') lines.push(`${who} failed to run.`);
  }
  return { agree: groups.size <= 1, lines };
}

export interface MatrixRow {
  span: Span;
  text: string;
  /** Per flavour: whether it matched exactly this span. */
  has: Record<string, boolean>;
  /** Not every flavour that ran has it. */
  split: boolean;
}

/** One row per distinct match across flavours, in text order. */
export function matrix(results: FlavourResult[], text: string, limit = 300): MatrixRow[] {
  const ran = results.filter((r) => r.outcome.kind === 'matched');
  const rows = new Map<string, MatrixRow>();
  for (const r of ran) {
    for (const m of r.matches) {
      const k = `${m.span.start}-${m.span.end}`;
      let row = rows.get(k);
      if (!row) {
        row = { span: m.span, text: text.slice(m.span.start, m.span.end), has: {}, split: false };
        rows.set(k, row);
      }
      row.has[r.flavour] = true;
    }
  }
  const out = [...rows.values()].sort((a, b) => a.span.start - b.span.start || a.span.end - b.span.end).slice(0, limit);
  for (const row of out) row.split = ran.some((r) => !row.has[r.flavour]);
  return out;
}
