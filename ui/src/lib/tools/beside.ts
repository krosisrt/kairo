/**
 * One question to a worker, with a time limit. WebKit does not end a regular expression with its
 * worker: `terminate()` returns, and the search goes on, on a processor core, for as long as the
 * pattern takes. So a worker that is given up is kept in sight until it answers, and while
 * MAX_LEFT are at work, given up or not, no other is started: each of them may be the next to stay.
 */
export const MAX_LEFT = 2;

export type Answer<T> = { done: T } | { slow: true } | { busy: true } | { error: string };

/** The workers whose search has not ended. */
const busy = new Set<Worker>();

/** What to say when no other search is started. */
export const BUSY = 'Slow patterns are still being searched for, and can’t be stopped. Wait, or start Kairo again';

function finish(worker: Worker): void {
  worker.terminate();
  busy.delete(worker);
}

/** Not wanted any more: ended at its answer, which may come much later. */
function leave(worker: Worker): void {
  const ended = () => finish(worker);
  worker.onmessage = ended;
  worker.onerror = ended;
}

/** Ask `make()`'s worker; `stop` when the answer is no longer wanted (`result` then never comes). */
export function askBeside<T>(make: () => Worker, ask: unknown, limitMs: number): { result: Promise<Answer<T>>; stop: () => void } {
  let stopped = false;
  let worker: Worker | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const result = new Promise<Answer<T>>((resolve) => {
    const start = () => {
      let w: Worker;
      try { w = make(); } catch (e) { resolve({ error: String(e) }); return; }
      worker = w;
      busy.add(w);
      const end = (a: Answer<T>) => { clearTimeout(timer); worker = null; resolve(a); };
      timer = setTimeout(() => { leave(w); end({ slow: true }); }, limitMs);
      w.onmessage = (e: MessageEvent<T>) => { finish(w); end({ done: e.data }); };
      w.onerror = (e) => { finish(w); end({ error: e.message || 'The pattern could not be tested' }); };
      w.postMessage(ask);
    };
    // One that was given up while typing may be about to end: wait for it as long as for an answer.
    const until = Date.now() + limitMs;
    const next = () => {
      if (stopped) return;
      if (busy.size < MAX_LEFT) start();
      else if (Date.now() >= until) resolve({ busy: true });
      else timer = setTimeout(next, 50);
    };
    next();
  });
  return {
    result,
    stop: () => {
      if (stopped) return;
      stopped = true;
      clearTimeout(timer);
      if (worker) { leave(worker); worker = null; }
    },
  };
}
