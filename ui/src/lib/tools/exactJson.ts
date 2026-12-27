/**
 * JSON read without losing digits. JSON.parse makes 12345678901234567890 into 12345678901234567000;
 * here a number that JavaScript cannot hold stays as it is written, in a `LongNumber`.
 */

/** Stands for a long number in a text until the text is written; no document has it. */
const MARK = `KairoLongNumber${crypto.randomUUID().replaceAll('-', '')}_`;

export class LongNumber {
  constructor(readonly raw: string) {}
  toJSON(): string { return MARK + this.raw; }
}

/** Whether JavaScript's number has all the digits: 15 it always has. */
export function fits(raw: string): boolean {
  const n = Number(raw);
  if (String(n) === raw) return true;
  const digits = raw.replace(/[eE].*$/, '').replace(/[-.]/g, '').replace(/^0+/, '');
  return Number.isFinite(n) && digits.length <= 15 && (n !== 0 || !digits);
}

export interface Exact {
  value: unknown;
  /** Keys that an object has more than once, by name: the last one's value is taken, as everywhere. */
  twice: string[];
}

/** Valid JSON, read (anything else: what JSON.parse throws). */
export function parseExact(text: string): Exact {
  const plain: unknown = JSON.parse(text);
  const twice = new Set<string>();
  let i = 0;
  const ws = () => { while (' \t\n\r'.includes(text[i] ?? 'x')) i++; };
  const string = (): string => {
    const from = i++;
    while (text[i] !== '"') i += text[i] === '\\' ? 2 : 1;
    return JSON.parse(text.slice(from, ++i)) as string;
  };
  const read = (): unknown => {
    ws();
    const c = text[i];
    if (c === '"') return string();
    if (c === '[') {
      const out: unknown[] = [];
      for (i++, ws(); text[i] !== ']'; ws()) {
        if (text[i] === ',') i++;
        out.push(read());
      }
      i++;
      return out;
    }
    if (c === '{') {
      const out: Record<string, unknown> = {};
      for (i++, ws(); text[i] !== '}'; ws()) {
        if (text[i] === ',') { i++; ws(); }
        const key = string();
        ws();
        i++; // the colon
        if (Object.hasOwn(out, key)) twice.add(key);
        // Not `out[key] =`: "__proto__" is a key as any other here.
        Object.defineProperty(out, key, { value: read(), enumerable: true, configurable: true, writable: true });
      }
      i++;
      return out;
    }
    const from = i;
    while (i < text.length && !' \t\n\r]},'.includes(text[i])) i++;
    const word = text.slice(from, i);
    if (word === 'true') return true;
    if (word === 'false') return false;
    if (word === 'null') return null;
    return fits(word) ? Number(word) : new LongNumber(word);
  };
  try {
    return { value: read(), twice: [...twice] };
  } catch (e) {
    // Nested too deep for this reader.
    if (e instanceof RangeError) return { value: plain, twice: [] };
    throw e;
  }
}

/** A long number as a word: for a reader that makes no `LongNumber` (YAML's keys must be text). */
export const markNumber = (raw: string): string => MARK + raw;

/** JSON.stringify, the long numbers as they were; one that is a key keeps the quotes of a key. */
export const stringifyExact = (value: unknown, indent?: number): string =>
  (JSON.stringify(value, null, indent) ?? 'null').replace(new RegExp(`"${MARK}([-+.\\deE]+)"(:?)`, 'g'), (_, n: string, key: string) => (key ? `"${n}":` : n));

/** For a writer that knows no `LongNumber`: they go through it as words (`marked`) and come back (`unmarked`). */
export function marked(value: unknown): unknown {
  if (value instanceof LongNumber) return value.toJSON();
  if (Array.isArray(value)) return value.map(marked);
  if (value && typeof value === 'object') {
    const out = {};
    for (const [k, v] of Object.entries(value)) Object.defineProperty(out, k, { value: marked(v), enumerable: true, configurable: true, writable: true });
    return out;
  }
  return value;
}
export const unmarked = (text: string): string => text.replace(new RegExp(`${MARK}([-+.\\deE]+)`, 'g'), '$1');

/** What to say of keys that are there twice; empty when none is. */
export const twiceNote = (twice: string[]): string =>
  !twice.length ? '' : ` · ${twice.slice(0, 3).map((k) => `“${k}”`).join(', ')}${twice.length > 3 ? ` and ${twice.length - 3} more keys are` : twice.length > 1 ? ' are' : ' is'} there twice in an object: the last value is taken`;
