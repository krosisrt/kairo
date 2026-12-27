/**
 * `testRegex` in a worker with a time limit: between two matches it can stop itself, but a pattern
 * that backtracks for hours inside one can only be left behind (see beside.ts).
 */
import { askBeside, BUSY } from './beside';
import { testRegex, type RegexResult } from './regex';

export interface RegexAsk { pattern: string; input: string; flags: string; limit: number }

/** With the start of the worker in it: its own limit is 250 ms (regex.ts). */
const LIMIT_MS = 1000;

/** The matches, and how to leave the search when its answer is no longer wanted. */
export function runRegex(ask: RegexAsk): { result: Promise<RegexResult>; stop: () => void } {
  const failed = (error: string): RegexResult => ({ error, matches: [], more: false, total: 0 });
  if (typeof Worker === 'undefined') return { result: Promise.resolve(testRegex(ask.pattern, ask.input, ask.flags, ask.limit)), stop: () => {} };
  const { result, stop } = askBeside<RegexResult>(() => new Worker(new URL('./regexWorker.ts', import.meta.url), { type: 'module' }), ask, LIMIT_MS);
  return {
    stop,
    result: result.then((a) => ('done' in a ? a.done
      : failed('slow' in a ? 'Stopped after 1 second: the pattern is slow on this text' : 'busy' in a ? BUSY : a.error))),
  };
}
