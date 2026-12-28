import { describe, expect, it } from 'vitest';
import examples from '../../../../skein/src/db/secrets_examples.json';
import { mayHoldSecret } from './secretText';

/** `{36}` in the core's own examples: 36 characters of it. The two rules are one. */
const token = 'q8Zt41LmX0vR7bKd2nYw'.repeat(4);
const madeUp = (s: string) => s.replace(/\{(\d+)\}/g, (_, n) => token.slice(0, +n));

describe('a text that may hold a secret', () => {
  it.each(examples.left_out.map(madeUp))('is left out: %s', (s) => expect(mayHoldSecret(s)).toBe(true));
  it.each(examples.kept.map(madeUp))('is kept: %s', (s) => expect(mayHoldSecret(s)).toBe(false));
  it.each(['{{ask:a:`', '-eyJabcdefgh', "E'\\"])('a long one takes no time: %s', (s) => {
    const from = performance.now();
    mayHoldSecret(s.repeat(200_000 / s.length) + '.eyJ');
    mayHoldSecret(`{{ask:${':`'.repeat(100_000)}`);
    expect(performance.now() - from).toBeLessThan(1000);
  });
  it('a long one takes no time', () => {
    const from = performance.now();
    for (const s of ['://a:', 'insert into a (', 'token ', "'x' ", "$$ ' ", "$a$ ' $b$ ", 'aB3-', '/* ']) mayHoldSecret(s.repeat(200_000 / s.length));
    expect(performance.now() - from).toBeLessThan(3000);
  });
});
