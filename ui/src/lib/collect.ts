/**
 * Give back the memory of what was closed (OCU-137).
 *
 * WebKit looks through all of a page's memory only once enough new memory was asked for: after closing eight terminals
 * and then doing nothing, 150 MB stayed for good. So some is asked for: empty buffers, never written to, which cost
 * nothing themselves. Measured in WebKit on macOS: three to five are enough, each under a millisecond.
 */
const AFTER_MS = 1500; // several tabs closed one after the other: once
const STEP_BYTES = 16 * 1024 * 1024;
const STEP_MS = 50;
const MOST_STEPS = 40;

/** Something old that nothing else holds: when it is gone, WebKit has looked through everything. */
let mark: object = {};
let timer: ReturnType<typeof setTimeout> | undefined;

export function collectSoon(): void {
  clearTimeout(timer);
  timer = setTimeout(() => {
    const seen = new WeakRef(mark);
    mark = {};
    let left = MOST_STEPS;
    const step = () => {
      if (!seen.deref() || left-- <= 0) return;
      new ArrayBuffer(STEP_BYTES);
      timer = setTimeout(step, STEP_MS);
    };
    step();
  }, AFTER_MS);
}
