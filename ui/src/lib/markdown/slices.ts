/**
 * Work on a long document's pieces in short slices, so that keys and scrolling get in between.
 */

/** Milliseconds of work before others get their turn. */
const SLICE = 8;

export interface Slices {
  stop: () => void;
}

/**
 * `step` on each of `from`, in order. The first slice runs at once, so a short document is done when
 * this returns. `part` gets what is done so far after each slice but the last, `whole` all of it.
 */
export function inSlices(from: string[], step: (piece: string) => string, whole: (out: string[]) => void, part?: (out: string[]) => void): Slices {
  const out: string[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  const go = () => {
    const end = performance.now() + SLICE;
    while (out.length < from.length) {
      out.push(step(from[out.length]));
      if (performance.now() >= end) break;
    }
    if (out.length === from.length) { whole(out); return; }
    timer = setTimeout(go);
    part?.([...out]);
  };
  go();
  return { stop: () => clearTimeout(timer) };
}

/** `f` with its answers for the last round's pieces kept: only what changed is worked out again. */
export class Kept {
  private last = new Map<string, string>();
  private now = new Map<string, string>();

  get(key: string, f: () => string): string {
    const v = this.now.get(key) ?? this.last.get(key) ?? f();
    this.now.set(key, v);
    return v;
  }

  /** The round is over: forget what it did not ask for. */
  turn(): void {
    this.last = this.now;
    this.now = new Map();
  }
}

/** Ranges in the text of all pieces together, handed out to the pieces, from each one's start. */
export function byPiece<T extends { start: number; end: number }>(lengths: number[], ranges: T[]): T[][] {
  const out: T[][] = lengths.map(() => []);
  let piece = 0;
  let base = 0;
  for (const r of ranges) {
    while (piece < lengths.length && r.start >= base + lengths[piece]) base += lengths[piece++];
    // One that runs into the next piece is marked in both.
    for (let p = piece, b = base; p < lengths.length && r.end > b; b += lengths[p++]) {
      const start = Math.max(r.start, b) - b;
      const end = Math.min(r.end, b + lengths[p]) - b;
      if (end > start) out[p].push({ ...r, start, end });
    }
  }
  return out;
}
