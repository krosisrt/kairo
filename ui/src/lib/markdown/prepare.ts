/** Long Markdown prepared in a worker, away from the thread that takes the keys. */
import type { Prepared } from './pieces';

/** Characters from which it is worth the detour; shorter documents are done in a few milliseconds. */
export const FAR_FROM = 48 * 1024;

let worker: Worker | null = null;
let next = 0;
const waiting = new Map<number, { done: (p: Prepared) => void; failed: (e: Error) => void }>();

function fail(why: string): void {
  worker?.terminate();
  worker = null;
  for (const w of waiting.values()) w.failed(new Error(why));
  waiting.clear();
}

function start(): Worker {
  const w = new Worker(new URL('./prepare.worker.ts', import.meta.url), { type: 'module' });
  w.onmessage = (e: MessageEvent<{ id: number; prepared?: Prepared; error?: string }>) => {
    const { id, prepared, error } = e.data;
    const one = waiting.get(id);
    waiting.delete(id);
    if (prepared) one?.done(prepared);
    else one?.failed(new Error(error ?? 'no answer'));
  };
  w.onerror = (e) => fail(e.message || 'the worker did not start');
  return w;
}

/** Prepared in the worker, or here if it cannot be used. */
export async function prepareFar(source: string): Promise<Prepared> {
  try {
    return await new Promise<Prepared>((done, failed) => {
      worker ??= start();
      const id = ++next;
      waiting.set(id, { done, failed });
      worker.postMessage({ id, source });
    });
  } catch (e) {
    console.error('Markdown prepared in the page:', e);
    const { loadExtras, renderPieces } = await import('./pieces');
    await loadExtras(source);
    return renderPieces(source);
  }
}
