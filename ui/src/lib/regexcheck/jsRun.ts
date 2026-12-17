/**
 * The Regex Checker's JavaScript engine: this app's own RegExp. Pure (no
 * Tauri), so the Web Worker and the tests can both run it.
 */
import type { Flags } from './flavours';
import { groupNames } from './flavours';

export interface Span {
  start: number;
  end: number;
}

export interface Group {
  index: number;
  name: string | null;
  span: Span | null;
}

export interface Match {
  span: Span;
  groups: Group[];
}

export type Outcome =
  | { kind: 'matched' }
  | { kind: 'rejected'; message: string; at: number | null }
  | { kind: 'stopped'; afterMs: number; reason: string }
  | { kind: 'notInstalled'; hint: string }
  | { kind: 'failed'; message: string };

export interface EngineResult {
  engine: string;
  version: string;
  outcome: Outcome;
  matches: Match[];
  total: number;
  more: boolean;
  replaced: string | null;
  elapsedUs: number;
}

export const MAX_LISTED = 1000;
export const MAX_COUNT = 100_000;

export interface JsRequest {
  pattern: string;
  flags: Flags;
  text: string;
  replace: string | null;
}

/** The JavaScript engine itself (pure: the Worker calls it; tests call it directly). */
export function runJs(req: JsRequest): EngineResult {
  const started = performance.now();
  const base = { engine: 'js', version: 'JavaScript (this app’s engine)', matches: [] as Match[], total: 0, more: false, replaced: null as string | null };
  const done = (o: Outcome, extra: Partial<EngineResult> = {}): EngineResult => ({
    ...base, ...extra, outcome: o, elapsedUs: Math.round((performance.now() - started) * 1000),
  });
  if (req.flags.x) return done({ kind: 'rejected', message: 'JavaScript has no x (extended) flag', at: null });
  const flags = 'gd' + (req.flags.i ? 'i' : '') + (req.flags.m ? 'm' : '') + (req.flags.s ? 's' : '') + (req.flags.u ? 'u' : '');
  let re: RegExp;
  try {
    re = new RegExp(req.pattern, flags);
  } catch (e) {
    return done({ kind: 'rejected', message: (e as Error).message.replace(/^Invalid regular expression: /, ''), at: null });
  }
  const names = groupNames(req.pattern);
  const matches: Match[] = [];
  let total = 0;
  let more = false;
  let m: RegExpExecArray | null;
  while ((m = re.exec(req.text))) {
    if (m[0] === '') re.lastIndex += req.flags.u && (req.text.codePointAt(m.index) ?? 0) > 0xffff ? 2 : 1;
    total++;
    if (matches.length < MAX_LISTED) {
      const ind = (m as RegExpExecArray & { indices?: ([number, number] | undefined)[] }).indices ?? [];
      const groups: Group[] = [];
      for (let g = 1; g < m.length; g++) {
        const sp = ind[g];
        groups.push({ index: g, name: names[g] ?? null, span: sp ? { start: sp[0], end: sp[1] } : null });
      }
      matches.push({ span: { start: m.index, end: m.index + m[0].length }, groups });
    }
    if (total >= MAX_COUNT) {
      more = true;
      break;
    }
  }
  let replaced: string | null = null;
  if (req.replace !== null) {
    try {
      replaced = req.text.replace(new RegExp(req.pattern, flags.replace('d', '')), req.replace);
    } catch (e) {
      replaced = `(the replacement failed: ${(e as Error).message})`;
    }
  }
  return done({ kind: 'matched' }, { matches, total, more, replaced });
}

