/**
 * Labels of notes and files (docs/labels/PLAN.md): what is worked out from them. They are kept by the
 * Rust side (src/labels.rs); a window's copy is in labels.svelte.ts.
 */

export type Tint = 'off' | 'light' | 'medium' | 'strong';

export interface Label {
  id: number;
  name: string;
  /** `#rrggbb`. */
  colour: string;
  tint: Tint;
}

/** A file and its labels' ids, the highest first; none: it has no labels any more. */
export interface FileLabels {
  path: string;
  labels: number[];
}

export interface LabelsState {
  labels: Label[];
  files: FileLabels[];
}

/** How far a page leans to its label's colour: the steps a folder of hosts has. */
export const TINTS: { value: Tint; label: string; amount: number }[] = [
  { value: 'off', label: 'Off', amount: 0 },
  { value: 'light', label: 'Light (4 %)', amount: 0.04 },
  { value: 'medium', label: 'Medium (8 %)', amount: 0.08 },
  { value: 'strong', label: 'Strong (14 %)', amount: 0.14 },
];

/** Of theme-kit's named colours, eight that are told apart, and from a light and a dark ground. */
export const LABEL_COLOURS: { hex: string; name: string }[] = [
  { hex: '#FF3B30', name: 'Red' },
  { hex: '#E66100', name: 'Pumpkin' },
  { hex: '#8A7200', name: 'Dark Gold' },
  { hex: '#26A269', name: 'Jade' },
  { hex: '#008CB4', name: 'Ocean' },
  { hex: '#3584E4', name: 'Cornflower' },
  { hex: '#9141AC', name: 'Purple' },
  { hex: '#E01B8A', name: 'Magenta' },
];

/** What Settings › Labels shows of a label's colour. */
export type LabelShow = 'dots' | 'page' | 'row';
export const LABEL_SHOWS: { value: LabelShow; label: string }[] = [
  { value: 'dots', label: 'Dots only' },
  { value: 'page', label: 'Dots, tab and page' },
  { value: 'row', label: 'The whole row too' },
];

export const labelShowFrom = (v: unknown): LabelShow => (v === 'dots' || v === 'row' ? v : 'page');

/** The dots a row has room for; the rest are a number. */
export const MAX_DOTS = 3;

/** The colour for a new label: the first of the eight not used yet, or else the one used least. */
export function nextColour(labels: readonly Label[]): string {
  const uses = (hex: string) => labels.filter((l) => l.colour.toLowerCase() === hex.toLowerCase()).length;
  return LABEL_COLOURS.reduce((best, c) => (uses(c.hex) < uses(best.hex) ? c : best)).hex;
}

/** The label called so, whatever the case, as the Rust side compares them. */
export function labelNamed(labels: readonly Label[], name: string): Label | undefined {
  const key = name.trim().split(/\s+/).join(' ').toLowerCase();
  return labels.find((l) => l.name.toLowerCase() === key);
}

/**
 * The labels a query asks for (`label:runbook`, `label:"two words"`), and the query without them: the same rule as
 * `split_labels` in src/search.rs. In a regular expression there are none.
 */
export function splitLabels(query: string, regex = false): { names: string[]; text: string } {
  const names: string[] = [];
  const kept: string[] = [];
  let rest = query.trim();
  if (regex) return { names, text: query };
  const quotedEnd = (at: number) => { const i = rest.indexOf('"', at + 1); return i === -1 ? rest.length : i + 1; };
  while (rest) {
    const isLabel = /^label:/i.test(rest);
    const space = rest.search(/\s/);
    const end = rest.startsWith('"') ? quotedEnd(0) : isLabel && rest[6] === '"' ? quotedEnd(6) : space === -1 ? rest.length : space;
    const name = isLabel ? rest.slice(6, end).replace(/^"+|"+$/g, '').trim() : '';
    if (name) names.push(name);
    else kept.push(rest.slice(0, end));
    rest = rest.slice(end).trimStart();
  }
  return { names, text: names.length ? kept.join(' ') : query };
}

/** The label being typed at the end of a query: where it starts, and what there is of its name. */
export function labelTyped(query: string): { at: number; part: string } | null {
  const m = /(?:^|\s)(label:(?:"([^"]*)|([^\s"]*)))$/i.exec(query);
  // Inside a quoted phrase it is text.
  if (!m || (query.slice(0, query.length - m[1].length).match(/"/g)?.length ?? 0) % 2) return null;
  return { at: query.length - m[1].length, part: m[2] ?? m[3] ?? '' };
}

/** A label's name as a query spells it. */
export const labelTerm = (name: string) => (/\s/.test(name) ? `label:"${name}"` : `label:${name}`);

/** `files` with what changed put in. */
export function withChanges(files: ReadonlyMap<string, number[]>, changed: readonly FileLabels[]): Map<string, number[]> {
  const out = new Map(files);
  for (const f of changed) {
    if (f.labels.length) out.set(f.path, f.labels);
    else out.delete(f.path);
  }
  return out;
}

/** The files that have every one of the labels `ids`. */
export function filesWith(files: ReadonlyMap<string, number[]>, ids: readonly number[]): Set<string> {
  const out = new Set<string>();
  for (const [path, own] of files) if (ids.every((id) => own.includes(id))) out.add(path);
  return out;
}

/** How many of `paths` have each label. */
export function countLabels(files: ReadonlyMap<string, number[]>, paths?: ReadonlySet<string>): Map<number, number> {
  const out = new Map<number, number>();
  for (const [path, own] of files) {
    if (paths && !paths.has(path)) continue;
    for (const id of own) out.set(id, (out.get(id) ?? 0) + 1);
  }
  return out;
}

/** The names, for a tooltip and a screen reader: colour is never the only sign. */
export const labelWords = (labels: readonly Label[]) =>
  labels.length ? `${labels.length === 1 ? 'Label' : 'Labels'}: ${labels.map((l) => l.name).join(', ')}` : '';

const HEX = /^#[0-9a-f]{6}$/i;

/** A layer of the label's colour over whatever is under it; none when its tint is off. */
export function tintLayer(label: Label | undefined): string | null {
  const amount = TINTS.find((t) => t.value === label?.tint)?.amount ?? 0;
  if (!label || !amount || !HEX.test(label.colour)) return null;
  const colour = `color-mix(in srgb, ${label.colour} ${Math.round(amount * 100)}%, transparent)`;
  return `linear-gradient(${colour}, ${colour})`;
}

/** Whether a document can have labels: a file, not an untitled one nor a page of Kairo's. */
export const canLabel = (path: string | null | undefined): path is string => !!path && path.startsWith('/');
