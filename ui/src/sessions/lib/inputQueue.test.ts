import { describe, expect, it } from 'vitest';
import { InputQueue } from './inputQueue';

/** A session whose keychain answers when `answer` is called, and which takes a write a moment later. */
function session() {
  const got: string[] = [];
  let answer = (_error?: string) => {};
  const off: number[] = [];
  let ticket = -1;
  const queue = new InputQueue({
    write: async (data) => {
      await Promise.resolve();
      got.push(data);
    },
    secret: (name, t) => {
      ticket = t;
      return new Promise((resolve, reject) => {
        answer = (error) => {
          if (error) return reject(new Error(error));
          if (!off.includes(t)) got.push(`<${name}>`);
          resolve();
        };
      });
    },
    callOff: async (t) => void off.push(t),
  });
  const settle = () => new Promise((r) => setTimeout(r, 0));
  return { queue, got, off, settle, answer: (e?: string) => answer(e), ticket: () => ticket };
}
const never = () => new AbortController().signal;

describe('what goes to a session', () => {
  it('sends a secret after the text before it, also while a key is on its way', async () => {
    const s = session();
    void s.queue.send('a'); // typed: in flight
    void s.queue.send('login ');
    const sent = s.queue.secret('pw', never());
    void s.queue.send('\r');
    await s.settle();
    s.answer();
    await sent;
    await s.settle();
    expect(s.got).toEqual(['a', 'login ', '<pw>', '\r']);
  });

  it('keeps what is typed while the keychain asks behind the secret', async () => {
    const s = session();
    const sent = s.queue.secret('pw', never());
    void s.queue.send('\r');
    void s.queue.send('x');
    await s.settle();
    expect(s.got).toEqual([]);
    s.answer();
    await sent;
    await s.settle();
    expect(s.got).toEqual(['<pw>', '\rx']);
  });

  it('calls a secret off when stopped, and what was typed goes on', async () => {
    const s = session();
    const stop = new AbortController();
    const sent = s.queue.secret('pw', stop.signal);
    void s.queue.send('\x03');
    await s.settle();
    stop.abort();
    await expect(sent).rejects.toThrow('stopped');
    await s.settle();
    s.answer(); // the keychain, minutes later
    await s.settle();
    expect(s.off).toEqual([s.ticket()]);
    expect(s.got).toEqual(['\x03']);
  });

  it('says why a secret was not sent, and goes on', async () => {
    const s = session();
    const sent = s.queue.secret('pw', never());
    void s.queue.send('b');
    await s.settle();
    s.answer('no secret named "pw" in the keychain');
    await expect(sent).rejects.toThrow('no secret named');
    await s.settle();
    expect(s.got).toEqual(['b']);
  });

  it('gives nothing of an ended session to the next one', async () => {
    const s = session();
    const stop = new AbortController();
    const first = s.queue.secret('pw', stop.signal);
    const second = s.queue.secret('other', never());
    const text = s.queue.send('rm -r old\r');
    await s.settle();
    stop.abort();
    s.queue.clear();
    await expect(first).rejects.toThrow('stopped');
    await expect(second).rejects.toThrow('has ended');
    await text;
    await s.settle();
    expect(s.got).toEqual([]);
  });
});
