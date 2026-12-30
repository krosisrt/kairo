import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

let gone = false;
let asked: number[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetModules();
  gone = false;
  asked = [];
  vi.stubGlobal('WeakRef', class { constructor(private o: object) {} deref() { return gone ? undefined : this.o; } });
  vi.stubGlobal('ArrayBuffer', class { constructor(n: number) { asked.push(n); } });
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

describe('collectSoon', () => {
  it('asks for memory until everything was looked through, and no longer', async () => {
    const { collectSoon } = await import('./collect');
    collectSoon();
    await vi.advanceTimersByTimeAsync(1400);
    expect(asked).toEqual([]);
    await vi.advanceTimersByTimeAsync(210);
    const before = asked.length;
    expect(before).toBeGreaterThan(1);
    gone = true;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(asked.length).toBe(before);
  });

  it('closing several asks once, and it gives up', async () => {
    const { collectSoon } = await import('./collect');
    for (let i = 0; i < 5; i++) { collectSoon(); await vi.advanceTimersByTimeAsync(500); }
    expect(asked).toEqual([]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(asked.length).toBe(40);
  });
});
