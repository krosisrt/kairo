/**
 * The toolbox: small developer tools that work on a value in the editor —
 * decode a JWT in a log line, turn an epoch into a date, reformat a JSON
 * fragment, generate a password. Pure functions only (no Svelte, no
 * CodeMirror), so each one is unit-tested on its own.
 *
 * Four kinds, and the kind decides where a result goes:
 *   inspect   → a popover; looking never changes the text
 *   transform → replaces the selection (one undo step); copies on a read-only tab
 *   convert   → a new untitled tab beside the source
 *   generate  → inserted at the cursor; copied on a read-only tab
 */

export type Kind = 'inspect' | 'transform' | 'convert' | 'generate';

/** What a tool knows about where it runs. */
export interface Ctx {
  /** The document's file name ("config.json"), for context-aware results. */
  fileName: string;
  /** A `langDetect` name, or null. */
  lang: string | null;
  readOnly: boolean;
  /** Milliseconds since the epoch; fixed in tests. */
  now: number;
  /** An IANA time zone ("Europe/Paris"); the local one by default. */
  tz: string;
  /** Indentation for formatted output. */
  tabSize: number;
}

export type Tone = 'ok' | 'warn' | 'bad';

export interface Badge {
  text: string;
  tone?: Tone;
}

/** One row of an Inspect card. */
export interface Fact {
  label: string;
  value: string;
  /** What a click copies; the value itself by default, nothing when false. */
  copy?: string | false;
  /** Shown in a quieter colour after the value ("· 10:42:07 UTC"). */
  note?: string;
  tone?: Tone;
  /** A CSS colour drawn as a swatch before the value. */
  swatch?: string;
}

export interface Section {
  title?: string;
  facts: Fact[];
}

/** A button on a card that replaces the value with another form of it. */
export interface CardAction {
  label: string;
  /** The replacement text. */
  text: string;
  /** A Transform tool that makes the same change: offers "Do All" for every such value in the file. */
  toolId?: string;
}

/** What the Inspect popover shows. */
export interface Card {
  /** The inspector that made it. */
  id: string;
  title: string;
  badges: Badge[];
  sections: Section[];
  /** A caveat shown in the footer ("Signature not checked"). */
  warning?: string;
  /** Replace the value with one of these. */
  actions?: CardAction[];
  /** "Open in New Tab": a longer form of the result. */
  doc?: NewDoc;
}

/** A document for a new untitled tab. */
export interface NewDoc {
  /** File name the tab shows; its extension picks the language. */
  name: string;
  text: string;
  /** Shown above the text: where it came from ("From config.json · JSON → YAML"). */
  note: string;
}

export type Output =
  | { type: 'text'; text: string }
  | { type: 'card'; card: Card }
  | { type: 'doc'; doc: NewDoc }
  /** A verdict on the text. `at` is where it fails, from 1, within the text given. */
  | { type: 'check'; ok: boolean; message: string; at?: { line: number; col: number } }
  | { type: 'error'; message: string };

/** A tool that takes text (the selection, or the value under the cursor) and gives a result. */
export interface Tool {
  id: string;
  title: string;
  kind: Exclude<Kind, 'generate'>;
  /** The submenu it is listed under ("Encode", "JSON", "Case"…). */
  group: string;
  /** More words the palette finds it by. */
  keywords?: string;
  /** Whether it can work on this text at all (otherwise listed but disabled). Cheap. */
  applies(input: string, ctx: Ctx): boolean;
  /** Whether the text is plainly this tool's subject: listed first, marked "detected". */
  detects?(input: string, ctx: Ctx): boolean;
  /** Works on whole lines: a selection is widened to the lines it touches. */
  lines?: boolean;
  /** Works on the whole document when nothing is selected. */
  wholeDoc?: boolean;
  /** Where the result goes, when the kind does not say it ("marks the line"). */
  destination?: string;
  run(input: string, ctx: Ctx): Output | Promise<Output>;
}

export class ToolError extends Error {}

export const text = (t: string): Output => ({ type: 'text', text: t });
export const card = (c: Card): Output => ({ type: 'card', card: c });
export const doc = (d: NewDoc): Output => ({ type: 'doc', doc: d });
export const fail = (message: string): Output => ({ type: 'error', message });
export const check = (ok: boolean, message: string, at?: { line: number; col: number }): Output =>
  ({ type: 'check', ok, message, ...(at ? { at } : {}) });

/** The base name without its extension: "config" for "config.json". */
export function stem(fileName: string): string {
  const base = fileName.split('/').pop() || 'untitled';
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(0, dot) : base;
}

/** A default context, for tests and for callers that know little. */
export function defaultCtx(over: Partial<Ctx> = {}): Ctx {
  let tz = 'UTC';
  try {
    tz = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    // keep UTC
  }
  return { fileName: '', lang: null, readOnly: false, now: Date.now(), tz, tabSize: 2, ...over };
}
