/**
 * Everything the editor paints on top of the text, as CodeMirror decorations:
 * the user's colour rules, pinned (⌥Space) highlights, the indent rainbow,
 * rainbow CSV, find hits and the line of a JSON error.
 *
 * All of it is computed for the visible lines only — the old pipeline built
 * HTML for every rendered row — and of a very long line (minified JSON) only
 * for the part in view. Except the list of find hits, which covers the
 * whole document so that "3/17" and next/previous see every occurrence.
 */
import { StateEffect, StateField, type Range, type Text, type Extension, type Transaction } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { ruleRanges, type ColorRule, type RuleRange } from '../highlightRules';
import { findRanges, type Matcher } from '../searchQuery';

export interface PinnedTerm {
  text: string;
  /** CSS background colour. */
  background: string;
}

export interface DecoConfig {
  rules: ColorRule[];
  pinned: PinnedTerm[];
  indentRainbow: boolean;
  /** The delimiter of a CSV whose columns are coloured; null otherwise. */
  csv: string | null;
  /** What to find (the find bar's query, else the sidebar's), or null. */
  matcher: Matcher | null;
  /** Index of the current hit, or -1. */
  current: number;
  /** 0-based line holding a JSON error, or -1. */
  errorLine: number;
}

export const NO_DECORATIONS: DecoConfig = {
  rules: [], pinned: [], indentRainbow: false, csv: null, matcher: null, current: -1, errorLine: -1,
};

export const setDecoConfig = StateEffect.define<DecoConfig>();

export const decoConfig = StateField.define<DecoConfig>({
  create: () => NO_DECORATIONS,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setDecoConfig)) return e.value;
    return value;
  },
});

export interface Hit { from: number; to: number }

/**
 * Where find looks: the whole document (null), or the ranges selected when
 * "find in selection" was turned on — carried through edits, so replacing
 * inside them keeps them whole.
 */
export const setFindScope = StateEffect.define<Hit[] | null>();

export const findScope = StateField.define<Hit[] | null>({
  create: () => null,
  update(scope, tr) {
    for (const e of tr.effects) if (e.is(setFindScope)) return e.value;
    if (!scope || !tr.docChanged) return scope;
    // Text typed at either edge of a range belongs to it.
    return scope.map((r) => ({ from: tr.changes.mapPos(r.from, -1), to: tr.changes.mapPos(r.to, 1) }));
  },
});

const scopeMark = Decoration.mark({ class: 'cm-find-scope' });
const scopeDecorations = EditorView.decorations.compute([findScope], (state) => {
  const scope = state.field(findScope);
  if (!scope) return Decoration.none;
  return Decoration.set(scope.filter((r) => r.to > r.from).map((r) => scopeMark.range(r.from, r.to)), true);
});

function inScope(hits: Hit[], scope: Hit[] | null): Hit[] {
  if (!scope) return hits;
  return hits.filter((h) => scope.some((r) => h.from >= r.from && h.to <= r.to));
}

function computeHits(doc: Text, matcher: Matcher | null): Hit[] {
  if (!matcher?.regexes.length) return [];
  return findRanges(doc.toString(), matcher).map((r) => ({ from: r.start, to: r.end }));
}

/**
 * The hits after an edit: those outside the changed lines carried over, the
 * changed lines searched again — not the whole document on every keystroke.
 * A term can't span lines (they split on whitespace), so this finds what a
 * full search would; a regex can, so regex mode searches everything.
 */
function updateHits(hits: Hit[], tr: Transaction, matcher: Matcher): Hit[] {
  if (matcher.isRegex) return computeHits(tr.state.doc, matcher);
  let from = Infinity;
  let to = -1;
  tr.changes.iterChangedRanges((_fa, _ta, fb, tb) => {
    from = Math.min(from, fb);
    to = Math.max(to, tb);
  });
  const doc = tr.state.doc;
  const start = doc.lineAt(from).from;
  const end = doc.lineAt(to).to;
  const before: Hit[] = [];
  const after: Hit[] = [];
  for (const h of hits) {
    const f = tr.changes.mapPos(h.from, 1);
    const t = tr.changes.mapPos(h.to, -1);
    if (t <= f) continue;
    if (t < start) before.push({ from: f, to: t });
    else if (f > end) after.push({ from: f, to: t });
  }
  const fresh = findRanges(doc.sliceString(start, end), matcher).map((r) => ({ from: r.start + start, to: r.end + start }));
  return [...before, ...fresh, ...after];
}

/** Every find hit in the document (within the find scope, if one is set), in order. */
export const findHits = StateField.define<Hit[]>({
  create: (state) => inScope(computeHits(state.doc, state.field(decoConfig).matcher), state.field(findScope)),
  update(hits, tr) {
    const matcher = tr.state.field(decoConfig).matcher;
    const scope = tr.state.field(findScope);
    if (matcher !== tr.startState.field(decoConfig).matcher || tr.effects.some((e) => e.is(setFindScope))) {
      return inScope(computeHits(tr.state.doc, matcher), scope);
    }
    if (!tr.docChanged) return hits;
    if (!matcher?.regexes.length) return [];
    return inScope(updateHits(hits, tr, matcher), scope);
  },
});

// ── Per-line painting ───────────────────────────────────────────────────────

const INDENT_COLORS = [
  'rgba(255,118,117,0.1)', 'rgba(253,203,110,0.1)', 'rgba(85,239,196,0.1)',
  'rgba(116,185,255,0.1)', 'rgba(162,155,254,0.1)', 'rgba(253,121,168,0.1)',
];
const CSV_COLORS = 6;

const marks = new Map<string, Decoration>();
/** Decorations are immutable and reusable; build each distinct one once. */
function mark(key: string, make: () => Decoration): Decoration {
  let d = marks.get(key);
  if (!d) {
    d = make();
    marks.set(key, d);
  }
  return d;
}

const hitMark = Decoration.mark({ class: 'find-hit' });
const currentHitMark = Decoration.mark({ class: 'find-hit current' });
const matchLine = Decoration.line({ class: 'cm-match-line' });
const currentMatchLine = Decoration.line({ class: 'cm-match-line cm-current-match' });
const errorLine = Decoration.line({ class: 'cm-json-error' });
const csvSep = Decoration.mark({ class: 'csv-sep' });

/** Longer lines are painted only where they are in view: one of 8 MB has 100,000s of matches. */
export const LONG_LINE = 10_000;
/** How far around that part the rules look, for a match that starts or ends outside it. */
const AROUND = 1000;

/**
 * And no more than this of them at once, several screens full. While CodeMirror works out how a long
 * line wraps it takes all of it as visible for a moment, and paints again when it knows.
 */
const MOST = 100_000;

/** The part of a line to paint, as offsets in it. */
export interface Part { start: number; end: number }

/** Leading whitespace in indent units: a tab, or up to `tabSize` spaces. */
function paintIndent(text: string, from: number, part: Part, tabSize: number, out: Range<Decoration>[]) {
  let i = 0;
  let level = 0;
  while (i < part.end) {
    let j = i;
    if (text[i] === '\t') j = i + 1;
    else while (j < Math.min(i + tabSize, text.length) && text[j] === ' ') j++;
    if (j === i) break;
    const bg = INDENT_COLORS[level % INDENT_COLORS.length];
    if (j > part.start) {
      out.push(mark(`indent:${bg}`, () => Decoration.mark({ attributes: { style: `background:${bg}` } })).range(from + i, from + j));
    }
    i = j;
    level++;
  }
}

/** CSV columns (quotes respected) in rotating colours, delimiters dimmed. */
function paintCsv(text: string, delim: string, from: number, part: Part, out: Range<Decoration>[]) {
  if (!text.includes(delim)) return;
  let start = 0;
  let col = 0;
  let quoted = false;
  const column = (end: number) => {
    if (end > start && end > part.start) {
      const c = col % CSV_COLORS;
      out.push(mark(`csv:${c}`, () => Decoration.mark({ class: `csv-c${c}` })).range(from + start, from + end));
    }
    col++;
  };
  // From the line's start, also when only a part is painted: the columns are counted from there.
  for (let i = 0; i < text.length && start < part.end; i++) {
    const ch = text[i];
    if (ch === '"') {
      if (quoted && text[i + 1] === '"') i++;
      else quoted = !quoted;
    } else if (ch === delim && !quoted) {
      column(i);
      if (i >= part.start) out.push(csvSep.range(from + i, from + i + 1));
      start = i + 1;
    }
  }
  if (start < part.end) column(text.length);
}

/** The rules' ranges in a part of a line. Exported for its test. */
export function rulesInPart(text: string, part: Part, rules: ColorRule[]): RuleRange[] {
  // Cut only at the end: `^` and what a rule wants before its match still see the line as it is.
  const seen = part.end + AROUND < text.length ? text.slice(0, part.end + AROUND) : text;
  return ruleRanges(seen, rules, Math.max(0, part.start - AROUND))
    .filter((r) => r.end > part.start && r.start < part.end)
    .map((r) => ({ ...r, start: Math.max(r.start, part.start), end: Math.min(r.end, part.end) }));
}

function paintRules(text: string, from: number, part: Part, rules: ColorRule[], out: Range<Decoration>[]) {
  for (const { start, end, color } of rulesInPart(text, part, rules)) {
    // The colour goes through a custom property and applies to everything
    // inside the span, so it wins over syntax colours however the marks nest.
    out.push(
      mark(`rule:${color}`, () => Decoration.mark({ class: 'cm-rule', attributes: { style: `--rule-color:${color}` } }))
        .range(from + start, from + end),
    );
  }
}

function paintPinned(text: string, from: number, part: Part, pinned: PinnedTerm[], out: Range<Decoration>[]) {
  for (const { text: term, background } of pinned) {
    if (!term) continue;
    const deco = mark(`pin:${background}`, () =>
      Decoration.mark({ attributes: { style: `background:${background};border-radius:2px` } }));
    const seen = part.end < text.length ? text.slice(0, part.end + term.length) : text;
    for (let i = seen.indexOf(term, Math.max(0, part.start - term.length)); i !== -1; i = seen.indexOf(term, i + term.length)) {
      out.push(deco.range(from + i, from + i + term.length));
    }
  }
}

/** First hit ending after `pos` (hits are sorted and don't overlap). */
function firstHitAfter(hits: Hit[], pos: number): number {
  let lo = 0;
  let hi = hits.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (hits[mid].to <= pos) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

function build(view: EditorView): DecorationSet {
  const { state } = view;
  const cfg = state.field(decoConfig);
  const hits = state.field(findHits);
  const tabSize = state.tabSize;
  const out: Range<Decoration>[] = [];

  // Visible ranges can share a line (around a fold, or in a long line); paint each line once, a long
  // one a part at a time.
  let lastLine = 0;
  let left = MOST;
  for (const { from, to } of view.visibleRanges) {
    for (let pos = from; pos <= to; ) {
      const line = state.doc.lineAt(pos);
      const again = line.number <= lastLine;
      const long = line.length > LONG_LINE;
      if (again && !long) {
        pos = line.to + 1;
        continue;
      }
      lastLine = line.number;
      const text = line.text;
      const part = long ? { start: pos - line.from, end: Math.min(to, line.to, pos + left) - line.from } : { start: 0, end: text.length };
      if (long) left -= part.end - part.start;
      if (cfg.indentRainbow) paintIndent(text, line.from, part, tabSize, out);
      if (cfg.csv) paintCsv(text, cfg.csv, line.from, part, out);
      if (cfg.rules.length) paintRules(text, line.from, part, cfg.rules, out);
      if (cfg.pinned.length) paintPinned(text, line.from, part, cfg.pinned, out);

      const end = line.from + part.end;
      for (let h = firstHitAfter(hits, line.from + part.start); h < hits.length && hits[h].from <= end; h++) {
        const s = Math.max(hits[h].from, line.from + part.start);
        const e = Math.min(hits[h].to, end);
        if (e > s) out.push((h === cfg.current ? currentHitMark : hitMark).range(s, e));
      }
      if (!again) {
        const on = (hit: Hit | undefined) => !!hit && hit.to > line.from && hit.from <= line.to;
        if (on(hits[firstHitAfter(hits, line.from)])) out.push((on(hits[cfg.current]) ? currentMatchLine : matchLine).range(line.from));
        if (line.number - 1 === cfg.errorLine) out.push(errorLine.range(line.from));
      }

      pos = line.to + 1;
    }
  }
  return Decoration.set(out, true);
}

const painter = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = build(view);
    }
    update(u: ViewUpdate) {
      if (
        u.docChanged ||
        u.viewportChanged ||
        u.startState.field(decoConfig) !== u.state.field(decoConfig) ||
        u.startState.tabSize !== u.state.tabSize
      ) {
        this.decorations = build(u.view);
      }
    }
  },
  { decorations: (p) => p.decorations },
);

/** The decoration machinery, with `config` as its starting configuration. */
export function decorations(config: DecoConfig): Extension {
  return [decoConfig.init(() => config), findScope, findHits, scopeDecorations, painter];
}
