import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { askBeside, MAX_LEFT } from './beside';

/** A worker that answers when told to. */
class Fake {
  static made: Fake[] = [];
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onerror: ((e: { message: string }) => void) | null = null;
  ended = false;
  constructor() { Fake.made.push(this); }
  postMessage(): void {}
  terminate(): void { this.ended = true; }
  answer(data: unknown): void { this.onmessage?.({ data }); }
}
const ask = () => askBeside<string>(() => new Fake() as unknown as Worker, {}, 1000);

beforeEach(() => { vi.useFakeTimers(); Fake.made = []; });
afterEach(() => { for (const w of Fake.made) if (!w.ended) w.answer(null); vi.useRealTimers(); });

describe('askBeside', () => {
  it('gives the answer and ends the worker', async () => {
    const q = ask();
    Fake.made[0].answer('yes');
    expect(await q.result).toEqual({ done: 'yes' });
    expect(Fake.made[0].ended).toBe(true);
  });

  it('leaves no more than MAX_LEFT searches running', async () => {
    for (let i = 0; i < MAX_LEFT; i++) {
      const q = ask();
      await vi.advanceTimersByTimeAsync(1000);
      expect(await q.result).toEqual({ slow: true });
    }
    const third = ask();
    await vi.advanceTimersByTimeAsync(1100);
    expect(await third.result).toEqual({ busy: true });
    expect(Fake.made.length).toBe(MAX_LEFT);
    // One of them ends at last: the next question is asked again.
    Fake.made[0].answer('late');
    const fourth = ask();
    expect(Fake.made.length).toBe(MAX_LEFT + 1);
    Fake.made[MAX_LEFT].answer('yes');
    expect(await fourth.result).toEqual({ done: 'yes' });
  });

  it('counts the searches at work too: two users of it never leave a third running', async () => {
    const slow = ask();
    await vi.advanceTimersByTimeAsync(1000);
    expect(await slow.result).toEqual({ slow: true });
    const second = ask();
    const third = ask();
    expect(Fake.made.length).toBe(MAX_LEFT);
    await vi.advanceTimersByTimeAsync(1100);
    expect(await second.result).toEqual({ slow: true });
    expect(await third.result).toEqual({ busy: true });
    expect(Fake.made.length).toBe(MAX_LEFT);
  });

  it('starts the one that waits when a search ends', async () => {
    const [a, b, c] = [ask(), ask(), ask()];
    expect(Fake.made.length).toBe(MAX_LEFT);
    Fake.made[0].answer('a');
    await vi.advanceTimersByTimeAsync(60);
    Fake.made[1].answer('b');
    Fake.made[2].answer('c');
    expect([await a.result, await b.result, await c.result]).toEqual([{ done: 'a' }, { done: 'b' }, { done: 'c' }]);
  });

  it('counts a search given up while typing, and waits for it to end', async () => {
    for (let i = 0; i < MAX_LEFT; i++) ask().stop();
    const q = ask();
    expect(Fake.made.length).toBe(MAX_LEFT);
    Fake.made[0].answer('late');
    await vi.advanceTimersByTimeAsync(60);
    Fake.made[MAX_LEFT].answer('yes');
    expect(await q.result).toEqual({ done: 'yes' });
  });
});
