/** Generators: passwords, passphrases, tokens, UUIDs, the time now. All from the secure random source. */
import { randomBytes, randomInt, toBase64, toHex } from './bytes';
import { uuidV4, uuidV7 } from './uuid';
import { formatEpoch, isoLocal, isoUtc, rfc2822 } from './time';
import wordlistText from './data/eff_large_wordlist.txt?raw';

export interface PasswordOptions {
  length: number;
  upper: boolean;
  lower: boolean;
  digits: boolean;
  symbols: boolean;
  /** Leave out characters that are easy to misread: I l 1 O 0 o, and | ` ' ". */
  noLookalikes: boolean;
  /** Only symbols that need no quoting in a shell or a .env file. */
  shellSafe: boolean;
}

export const DEFAULT_PASSWORD: PasswordOptions = {
  length: 24, upper: true, lower: true, digits: true, symbols: true, noLookalikes: true, shellSafe: false,
};

const UPPER = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';
const LOWER = 'abcdefghijklmnopqrstuvwxyz';
const DIGITS = '0123456789';
const SYMBOLS = '!@#$%^&*()-_=+[]{};:,.<>/?~|`\'"';
const SHELL_SAFE_SYMBOLS = '-_.,:+=@%^';
const LOOKALIKES = new Set('Il1O0o|`\'"');

export function passwordSets(o: PasswordOptions): string[] {
  const keep = (s: string) => (o.noLookalikes ? [...s].filter((c) => !LOOKALIKES.has(c)).join('') : s);
  const sets: string[] = [];
  if (o.upper) sets.push(keep(UPPER));
  if (o.lower) sets.push(keep(LOWER));
  if (o.digits) sets.push(keep(DIGITS));
  if (o.symbols) sets.push(keep(o.shellSafe ? SHELL_SAFE_SYMBOLS : SYMBOLS));
  return sets.filter(Boolean);
}

/** Bits of entropy of a password made with these options. */
export function passwordBits(o: PasswordOptions): number {
  const n = passwordSets(o).join('').length;
  return n > 1 ? o.length * Math.log2(n) : 0;
}

/**
 * A random password with at least one character of every chosen set. Drawn
 * uniformly from the whole alphabet and redrawn when a set is missing, so
 * every valid password is equally likely.
 */
export function password(o: PasswordOptions): string {
  const sets = passwordSets(o);
  if (!sets.length) throw new Error('Choose at least one kind of character');
  const length = Math.max(sets.length, Math.min(256, Math.floor(o.length)));
  const all = sets.join('');
  for (let tries = 0; tries < 1000; tries++) {
    let out = '';
    for (let i = 0; i < length; i++) out += all[randomInt(all.length)];
    if (sets.every((s) => [...out].some((c) => s.includes(c)))) return out;
  }
  throw new Error('Could not satisfy the options');
}

let words: string[] | null = null;
export function wordlist(): string[] {
  words ??= wordlistText.split('\n').map((w) => w.trim()).filter(Boolean);
  return words;
}

export interface PassphraseOptions {
  words: number;
  separator: string;
  capitalize: boolean;
  /** Add a random digit to one word. */
  number: boolean;
}

export const DEFAULT_PASSPHRASE: PassphraseOptions = { words: 6, separator: '-', capitalize: false, number: false };

export function passphraseBits(o: PassphraseOptions): number {
  return o.words * Math.log2(wordlist().length) + (o.number ? Math.log2(10 * o.words) : 0);
}

/** Diceware-style: words from the EFF large word list (7,776 words, 12.9 bits each). */
export function passphrase(o: PassphraseOptions): string {
  const list = wordlist();
  const n = Math.max(3, Math.min(20, Math.floor(o.words)));
  const picked = Array.from({ length: n }, () => list[randomInt(list.length)]);
  const out = picked.map((w) => (o.capitalize ? w.charAt(0).toUpperCase() + w.slice(1) : w));
  if (o.number) {
    const i = randomInt(n);
    out[i] += String(randomInt(10));
  }
  return out.join(o.separator);
}

export type TokenFormat = 'hex' | 'base64' | 'base64url';

export function token(bytes: number, format: TokenFormat): string {
  const b = randomBytes(Math.max(1, Math.min(1024, Math.floor(bytes))));
  return format === 'hex' ? toHex(b) : toBase64(b, format === 'base64url');
}

export type NowFormat = 'epoch' | 'epochMs' | 'isoUtc' | 'isoLocal' | 'rfc2822';

export const NOW_FORMATS: { id: NowFormat; label: string }[] = [
  { id: 'isoUtc', label: 'ISO 8601, UTC' },
  { id: 'isoLocal', label: 'ISO 8601, local' },
  { id: 'epoch', label: 'Unix seconds' },
  { id: 'epochMs', label: 'Unix milliseconds' },
  { id: 'rfc2822', label: 'RFC 2822' },
];

export function now(format: NowFormat, ms: number, tz: string): string {
  switch (format) {
    case 'epoch': return formatEpoch(Math.floor(ms / 1000) * 1000, 's');
    case 'epochMs': return String(ms);
    case 'isoUtc': return isoUtc(Math.floor(ms / 1000) * 1000);
    case 'isoLocal': return isoLocal(Math.floor(ms / 1000) * 1000, tz);
    case 'rfc2822': return rfc2822(ms);
  }
}

export { uuidV4, uuidV7 };

/** "≈ 151 bits", and how strong that is. */
export function strength(bits: number): { label: string; tone: 'bad' | 'warn' | 'ok' } {
  if (bits < 50) return { label: 'weak', tone: 'bad' };
  if (bits < 80) return { label: 'fair', tone: 'warn' };
  if (bits < 128) return { label: 'strong', tone: 'ok' };
  return { label: 'very strong', tone: 'ok' };
}
