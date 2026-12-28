/**
 * The SQL editor of a query tab (SKEIN-68): CodeMirror 6 with lang-sql, as Kairo's editor. A
 * chunk of its own: DatabaseTab loads it when the first database tab opens.
 */
import { acceptCompletion, autocompletion, currentCompletions, moveCompletionSelection, selectedCompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory } from '@codemirror/commands';
import { bracketMatching, HighlightStyle, indentUnit, syntaxHighlighting } from '@codemirror/language';
import { PostgreSQL, sql, type SQLDialect, SQLite, StandardSQL } from '@codemirror/lang-sql';
import { Compartment, EditorState, Facet, Prec, RangeSet, StateEffect, StateField, Transaction, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, drawSelection, EditorView, gutter, GutterMarker, keymap, lineNumbers, placeholder } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import Play from 'lucide/dist/esm/icons/play.mjs';
import Save from 'lucide/dist/esm/icons/save.mjs';
import Square from 'lucide/dist/esm/icons/square.mjs';
import type { Names } from './names';
import { linked, linkField, setLink, type Link } from './sqlLink';
import { namePlace, type NamePlace } from './sqlNames';
import type { Moves } from './results';
import type { Put } from './sqlPut';
import { holes, statementAt, statements, type Span } from './sqlText';

const DIALECTS: Record<string, SQLDialect> = { postgres: PostgreSQL, sqlite: SQLite };

/** The scheme's syntax colours (theme-kit `ResolvedScheme.syntax`), set as --hl-* on the tab. */
const v = (name: string) => `var(--hl-${name})`;
const colours = HighlightStyle.define([
  { tag: [t.keyword, t.operatorKeyword, t.modifier, t.bool, t.null], color: v('keyword') },
  { tag: [t.string, t.special(t.string), t.character], color: v('string') },
  { tag: t.number, color: v('number') },
  { tag: [t.comment, t.lineComment, t.blockComment], color: v('comment'), fontStyle: 'italic' },
  { tag: [t.typeName, t.standard(t.name)], color: v('type') },
  { tag: t.special(t.name), color: v('variable') },
]);

const look = EditorView.theme({
  '&': { height: '100%', color: 'var(--text-primary)', backgroundColor: 'transparent' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', overflow: 'auto' },
  '.cm-content': { padding: '6px 0', caretColor: 'var(--text-primary)' },
  // The caret says where the keys go.
  '&.cm-focused .cm-content:focus-visible': { outline: 'none' },
  '.cm-line': { padding: '0 10px 0 6px' },
  // Opaque: a long line scrolled sideways does not show through the numbers.
  '.cm-gutters': { backgroundColor: 'var(--bg-code)', color: 'var(--text-secondary)', border: 'none', borderRight: '1px solid var(--border-divider)' },
  '.cm-lineNumbers .cm-gutterElement': { padding: '0 6px 0 10px', minWidth: '30px' },
  '.cm-cursor': { borderLeftColor: 'var(--text-primary)' },
  '.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    background: 'color-mix(in srgb, var(--accent) 40%, transparent)',
  },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'var(--bg-item-active)', color: 'inherit' },
  '.cm-placeholder': { color: 'var(--text-tertiary)' },
  // The statement Run takes, when there are several.
  // The button that runs a query, before its first line (owner, 2026-12-27, OCU-95).
  '.cm-run .cm-gutterElement': { boxSizing: 'border-box', display: 'flex', width: '46px', padding: '0 1px' },
  '.cm-run .cm-gutterElement > span': { display: 'flex' },
  '.cm-run button': { color: 'var(--accent-line)' },
  '.cm-run button.cm-writes': { color: 'var(--group-staging)' },
  '.cm-run button:disabled': { cursor: 'default' },
  // Save, while the pointer is over the query (OCU-108): its place is kept, so nothing moves.
  '.cm-run button.cm-save': { color: 'var(--text-secondary)', visibility: 'hidden' },
  '.cm-run .cm-over button.cm-save, .cm-run .cm-gutterElement:hover button.cm-save': { visibility: 'visible' },
  // The query whose result is shown, when there are several.
  '.cm-shown': { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' },
  // What it gave, at the end of its first line: not text of the editor, and never over it.
  '.cm-said': { position: 'relative', paddingRight: '200px' },
  '.cm-said::after': { content: 'attr(data-said)', position: 'absolute', top: '0', right: '14px', color: 'var(--text-secondary)', fontFamily: 'var(--font-system)', fontSize: '11px', pointerEvents: 'none' },
  '.cm-runs': { boxShadow: 'inset 2px 0 var(--accent-line)' },
  // A value's place, `{{ask:Label}}`, with its example if it has one.
  '.cm-value': { background: 'color-mix(in srgb, var(--accent) 16%, transparent)', borderRadius: '3px' },
  '.cm-tooltip': { background: 'var(--bg-raised)', color: 'var(--text-primary)', border: '1px solid var(--border-subtle)', borderRadius: '8px', boxShadow: 'var(--shadow-popover)' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'inherit', fontSize: '12px', padding: '4px' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': { display: 'flex', gap: '12px', alignItems: 'center', height: '26px', padding: '0 8px', borderRadius: '4px' },
  '.cm-tooltip-autocomplete ul li[aria-selected]': { background: 'var(--bg-item-sel)', color: 'var(--text-selected)' },
  '.cm-completionLabel': { fontFamily: 'var(--font-mono)' },
  '.cm-completionDetail': { marginLeft: 'auto', fontStyle: 'normal', opacity: '0.75' },
  '.cm-wrong': { textDecoration: 'underline wavy var(--group-prod)', textUnderlineOffset: '3px' },
});

/** Settings › General › Font size and Line height, as the code editor's (OCU-109). */
export interface TextSize {
  font: number;
  /** A line's height in pixels. */
  line: number;
}
/** Each size's own once: what an editor puts on the page stays there when it is closed. */
const sizes = new Map<string, Extension>();
const sized = ({ font, line }: TextSize): Extension => {
  const key = `${font}/${line}`;
  let theme = sizes.get(key);
  if (!theme) sizes.set(key, (theme = EditorView.theme({ '&': { fontSize: `${font}px` }, '.cm-scroller': { lineHeight: `${line}px` }, '.cm-run button': { height: `${Math.min(line, 22)}px`, marginTop: `${Math.max(0, Math.floor((line - 22) / 2))}px` } })));
  return theme;
};

const setWrong = StateEffect.define<Span | null>();
const wrong = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(d, tr) {
    for (const e of tr.effects)
      if (e.is(setWrong)) return e.value && e.value.to > e.value.from ? Decoration.set([Decoration.mark({ class: 'cm-wrong' }).range(e.value.from, e.value.to)]) : Decoration.none;
    // An edit answers it.
    return tr.docChanged ? Decoration.none : d;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** The text's statements, found once for all that asks. */
const parts = Facet.define<Span[], Span[]>({ combine: (v) => v[0] ?? [] });
const findParts = (dialect: string | null): Extension =>
  StateField.define<Span[]>({
    create: (s) => statements(s.doc.toString(), dialect),
    update: (v, tr) => (tr.docChanged ? statements(tr.newDoc.toString(), dialect) : v),
    provide: (f) => parts.from(f),
  });

/** The start of each line a span touches. */
function linesOf(s: EditorState, at: Span): number[] {
  const out = [];
  for (let n = s.doc.lineAt(at.from).number; n <= s.doc.lineAt(at.to).number; n++) out.push(s.doc.line(n).from);
  return out;
}

/** A line down the side of the statement under the caret. */
const runs = EditorView.decorations.compute([parts, 'selection'], (s) => {
  const all = s.facet(parts);
  const at = all.length > 1 ? statementAt(s.doc.toString(), s.selection.main.head, null, all) : null;
  return at ? Decoration.set(linesOf(s, at).map((l) => Decoration.line({ class: 'cm-runs' }).range(l))) : Decoration.none;
});

/** What the tab shows beside the queries. */
export interface Marks {
  /** A query can be run now. */
  can: boolean;
  /** Running one may change data. */
  writes: boolean;
  /** The query that runs, once it is worth a Stop button. */
  running: { at: number; stopping: boolean } | null;
  /** The query whose result is on screen. */
  shown: Span | null;
  /** What each query gave. */
  said: { at: number; text: string }[];
  /** The text is a saved query's, as its file has it: alone, there is nothing to save. */
  kept: boolean;
}
/** The query under the pointer, by its start. */
const setOver = StateEffect.define<number | null>();
const over = StateField.define<number | null>({
  create: () => null,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setOver)) return e.value;
    return tr.docChanged ? null : v;
  },
});
const setMarks = StateEffect.define<Marks>();
const marks = StateField.define<Marks>({
  create: () => ({ can: false, writes: false, running: null, shown: null, said: [], kept: false }),
  update(m, tr) {
    for (const e of tr.effects) if (e.is(setMarks)) return e.value;
    if (!tr.docChanged) return m;
    const to = (at: number, side = 1) => tr.changes.mapPos(at, side);
    return { ...m, running: m.running && { ...m.running, at: to(m.running.at) }, shown: m.shown && { from: to(m.shown.from), to: Math.max(to(m.shown.from), to(m.shown.to, -1)) }, said: m.said.map((x) => ({ ...x, at: to(x.at) })) };
  },
  provide: (f) =>
    EditorView.decorations.compute([f, parts], (s) => {
      const m = s.field(f);
      const out = m.shown && s.facet(parts).length > 1 ? linesOf(s, m.shown).map((l) => Decoration.line({ class: 'cm-shown' }).range(l)) : [];
      const taken = new Set<number>();
      for (const { at, text } of m.said) {
        const line = s.doc.lineAt(at).from;
        if (taken.has(line)) continue;
        taken.add(line);
        out.push(Decoration.line({ class: 'cm-said', attributes: { 'data-said': text } }).range(line));
      }
      return Decoration.set(out, true);
    }),
});

/** An icon as Icon.svelte draws it, outside Svelte. */
function icon(nodes: readonly (readonly [string, object])[], fill: string): SVGElement {
  const make = (tag: string, attrs: object) => {
    const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, value] of Object.entries(attrs)) e.setAttribute(k, String(value));
    return e;
  };
  const svg = make('svg', { width: 11, height: 11, viewBox: '0 0 24 24', fill, stroke: 'currentColor', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' });
  svg.append(...nodes.map(([tag, attrs]) => make(tag, attrs)));
  return svg as SVGElement;
}

/** Run, or Stop in its place while the query runs; then Save. */
class RunButton extends GutterMarker {
  constructor(
    readonly n: number,
    readonly kind: 'run' | 'stop',
    readonly off: boolean,
    readonly writes: boolean,
    readonly mod: string,
    /** What Save takes: this query, the whole text, or nothing. */
    readonly saves: 'one' | 'all' | null,
    readonly over: boolean,
  ) {
    super();
  }
  eq(o: RunButton) {
    return o.n === this.n && o.kind === this.kind && o.off === this.off && o.writes === this.writes && o.saves === this.saves && o.over === this.over;
  }
  toDOM() {
    const b = document.createElement('button');
    const stop = this.kind === 'stop';
    b.type = 'button';
    // The keys have ⌘Enter: Tab goes from the bar to the text, not through every query.
    b.tabIndex = -1;
    b.className = `tk-icon-btn tk-small${stop ? ' tk-danger-on' : this.writes ? ' cm-writes' : ''}`;
    b.disabled = this.off;
    b.title = stop ? `Stop it (${this.mod}.)` : `Run this query${this.writes ? '. It may change data' : ''} (${this.mod}⏎ runs the one with the caret)`;
    b.setAttribute('aria-label', stop ? 'Stop' : `Run query ${this.n}`);
    b.append(icon(stop ? Square : Play, 'currentColor'));
    const both = document.createElement('span');
    if (this.over) both.className = 'cm-over';
    both.append(b);
    if (this.saves) {
      const s = document.createElement('button');
      s.type = 'button';
      s.tabIndex = -1;
      s.className = 'tk-icon-btn tk-small cm-save';
      s.title = this.saves === 'all' ? `Save the query (${this.mod}S)` : `Save this query by itself (${this.mod}S saves the whole text)`;
      s.setAttribute('aria-label', `Save query ${this.n}`);
      s.append(icon(Save, 'none'));
      both.append(s);
    }
    return both;
  }
}

/** One button a line: of two queries on it, the first (or the one with the caret, when pressed). */
function buttons(mod: string) {
  const find = (s: EditorState): RangeSet<RunButton> => {
    const m = s.field(marks);
    const stop = m.running && s.doc.lineAt(m.running.at).from;
    const at = new Map<number, RunButton>();
    const all = s.facet(parts);
    const saves = all.length > 1 ? 'one' : m.kept ? null : 'all';
    const under = s.field(over);
    for (const [i, p] of all.entries()) {
      const line = s.doc.lineAt(p.from).from;
      if (!at.has(line)) at.set(line, new RunButton(i + 1, 'run', !m.can, m.writes, mod, saves, p.from === under));
    }
    // A selection that runs may start on any line.
    if (stop !== null && m.running) at.set(stop, new RunButton(0, 'stop', m.running.stopping, false, mod, null, false));
    return RangeSet.of([...at].map(([line, b]) => b.range(line)), true);
  };
  return StateField.define<RangeSet<RunButton>>({
    create: find,
    update: (v, tr) => (tr.docChanged || tr.startState.field(marks) !== tr.state.field(marks) || tr.startState.field(over) !== tr.state.field(over) || tr.startState.facet(parts) !== tr.state.facet(parts) ? find(tr.state) : v),
  });
}

/** The values' places. */
function values(dialect: string | null): Extension {
  const find = (s: EditorState): DecorationSet => Decoration.set(holes(s.doc.toString(), dialect).map((h) => Decoration.mark({ class: 'cm-value' }).range(h.from, h.to)));
  return StateField.define<DecorationSet>({
    create: find,
    update: (d, tr) => (tr.docChanged ? find(tr.state) : d),
    provide: (f) => EditorView.decorations.from(f),
  });
}

/** A saved query offered for the word before the caret. */
export interface Offer {
  name: string;
  file: string;
  sql: string;
}

export interface SqlEditor {
  text(): string;
  /** Replaces everything as one edit: Undo brings the old text back. `link`: the saved query it
   *  is, or null. */
  load(text: string, link?: Link | null): void;
  /** Puts a query below the text, as one edit, with the caret in it. The text is no saved query's then. */
  add(p: Put): void;
  /** The caret to a place, in sight. */
  go(at: number): void;
  link(): Link | null;
  /** The text was saved to its query's file, or the file was renamed: not an edit. */
  relink(link: Link | null): void;
  /** What Run takes: the selected text, or the statement under the caret. */
  chosen(): (Span & { text: string }) | null;
  /** Marks a place, and with `go` puts the caret there. */
  mark(at: Span | null, go?: boolean): void;
  dialect(name: string | null): void;
  size(s: TextSize): void;
  /** Each statement of the text. */
  statements(): Span[];
  /** What is shown beside the queries. */
  show(m: Marks): void;
  focus(): void;
  destroy(): void;
}

export interface Options {
  hint: string;
  size: TextSize;
  /** The key that goes with Enter and with the full stop. */
  mod: string;
  onrun: () => void;
  onstop: () => void;
  /** Save beside a query was pressed: its text, or null when it is the only one. */
  onsave: (sql: string | null) => void;
  /** The text was edited: where its places are now. Before `onchange`. */
  onedit: (moves: Moves) => void;
  /** The text, the caret or the saved query changed. */
  onchange: () => void;
  /** The saved query a short word stands for, or null. */
  offer: (word: string) => Offer | null;
  /** A short word alone became its query. */
  onloaded: () => void;
  /** The database's names for a place in a statement. */
  names: (at: NamePlace) => Promise<Names>;
}

/** Focuses the editor and leaves everything scrolled as it was. WebKit from 26 on scrolls to the old
 *  selection even when told not to. CodeMirror puts that right only when the user agent names
 *  Safari's version, which a web view inside an app does not. */
function focusInPlace(view: EditorView) {
  const was: [Element, number, number][] = [];
  for (let e: Element | null = view.contentDOM; e; e = e.parentElement) was.push([e, e.scrollLeft, e.scrollTop]);
  view.focus();
  for (const [e, left, top] of was) {
    if (e.scrollLeft !== left) e.scrollLeft = left;
    if (e.scrollTop !== top) e.scrollTop = top;
  }
}

export function sqlEditor(parent: HTMLElement, o: Options): SqlEditor {
  const slot = new Compartment();
  const sizeSlot = new Compartment();
  let name: string | null = null;
  const language = (d: string | null): Extension => [sql({ dialect: DIALECTS[d ?? ''] ?? StandardSQL }), findParts(d), values(d)];

  /** The short word that ends at `pos`, when a query has exactly that one. */
  const wordAt = (s: EditorState, pos: number): (Span & { word: string; offer: Offer }) | null => {
    const line = s.doc.lineAt(pos);
    const word = /[\p{L}_][\p{L}\p{N}_]*$/u.exec(line.text.slice(0, pos - line.from))?.[0];
    // Not the start of a longer word, nor the part of a name after a dot.
    if (!word || /^[\p{L}\p{N}_$.]/u.test(line.text.slice(pos - line.from)) || /[.$"\p{N}]$/u.test(line.text.slice(0, pos - line.from - word.length))) return null;
    const offer = o.offer(word);
    return offer && { from: pos - word.length, to: pos, word, offer };
  };
  const put = (view: EditorView, w: Span & { offer: Offer }) => {
    // Alone in the editor, the word was the whole text: that query is loaded.
    const whole = !view.state.doc.toString().slice(0, w.from).trim() && !view.state.doc.toString().slice(w.to).trim();
    view.dispatch({
      changes: whole ? { from: 0, to: view.state.doc.length, insert: w.offer.sql } : { from: w.from, to: w.to, insert: w.offer.sql },
      selection: { anchor: whole ? 0 : w.from + w.offer.sql.length },
      effects: whole ? [setLink.of({ file: w.offer.file, was: w.offer.sql })] : [],
      annotations: isolateHistory.of('full'),
      userEvent: 'input.complete',
      scrollIntoView: true,
    });
    if (whole) o.onloaded();
  };
  const complete = (ctx: CompletionContext): CompletionResult | null => {
    const w = wordAt(ctx.state, ctx.pos);
    if (!w) return null;
    const one: Completion = { label: w.word, detail: w.offer.name, apply: (view) => put(view, w) };
    return { from: w.from, options: [one], filter: false };
  };
  /** The database's names: tables where a table goes, else the columns of the statement's tables. */
  const named = async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    const at = namePlace(ctx.state.doc.toString(), ctx.pos, name);
    if (!at || !(ctx.explicit || at.word || at.of.length)) return null;
    const found = await o.names(at);
    if (ctx.aborted || !found.items.length) return null;
    // The word is whole already: nothing to offer, and the arrows stay the caret's. Unless it is a
    // query's short word too: then both are shown, or Tab would put the query there unannounced.
    if (found.items.length === 1 && found.items[0].sql === at.word && !wordAt(ctx.state, ctx.pos)) return null;
    return {
      from: at.from,
      // Among equals the database's order: a table's columns as they stand in it.
      options: found.items.map((n, i): Completion => ({ label: n.name, detail: n.detail || n.kind, type: n.kind, apply: n.sql, boost: -i / 1000 })),
      // Not all of them: a longer word is asked about again.
      validFor: found.more ? undefined : /^[\p{L}\p{N}_$]*$/u,
    };
  };
  const run = buttons(o.mod);
  /** The query a button of the line at `line` is for: of two on it, the one with the caret, else the first. */
  const meant = (s: EditorState, line: Span) => {
    const here = s.facet(parts).filter((p) => p.from >= line.from && p.from <= line.to);
    const { head } = s.selection.main;
    const own = here.find((p) => head >= p.from && head <= p.to);
    return { own, at: own ?? here[0] };
  };
  /** The query on the line under the pointer, wherever on the line it is. */
  const pointed = (view: EditorView, y: number) => {
    const { state: s, documentTop, contentHeight } = view;
    if (y < documentTop || y > documentTop + contentHeight) return null;
    const line = view.lineBlockAtHeight(y - documentTop);
    return s.facet(parts).find((p) => p.to >= line.from && s.doc.lineAt(p.from).from <= line.to)?.from ?? null;
  };
  const point = (view: EditorView, at: number | null) => {
    if (view.state.field(over) !== at) view.dispatch({ effects: setOver.of(at) });
  };
  /** The button of the line at `line` was pressed: the caret goes to its query, whose values are then asked for. */
  const press = (view: EditorView, line: Span) => {
    const { main } = view.state.selection;
    const { own, at } = meant(view.state, line);
    if (!at) return;
    if (!own || !main.empty) view.dispatch({ selection: { anchor: own ? main.head : at.from } });
    focusInPlace(view);
    o.onrun();
  };
  const view = new EditorView({
    parent,
    state: EditorState.create({
      extensions: [
        marks,
        over,
        run,
        EditorView.domEventObservers({ mousemove: (e, v) => point(v, pointed(v, e.clientY)) }),
        gutter({
          class: 'cm-run',
          markers: (v) => v.state.field(run),
          initialSpacer: () => new RunButton(0, 'run', true, false, o.mod, null, false),
          domEventHandlers: {
            // The keys stay in the text.
            mousedown: () => true,
            mousemove: (v, _, e) => (point(v, pointed(v, (e as MouseEvent).clientY)), false),
            click: (v, line, e) => {
              const b = (e.target as Element).closest('button');
              if (!b || b.disabled) return false;
              if (b.classList.contains('cm-save')) {
                const { at } = meant(v.state, line);
                if (at) o.onsave(v.state.facet(parts).length > 1 ? v.state.sliceDoc(at.from, at.to) : null);
              } else if (b.classList.contains('tk-danger-on')) o.onstop();
              else press(v, line);
              return true;
            },
          },
        }),
        lineNumbers(),
        runs,
        history(),
        linked,
        drawSelection(),
        // The saved queries' short words and the database's names; nothing chosen until Tab or the
        // arrows say so: Enter stays a new line. No delay before a choice counts: it is always the
        // user's own, and a Tab too early would indent.
        autocompletion({ override: [complete, named], selectOnOpen: false, icons: false, interactionDelay: 0 }),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) o.onedit(u.changes);
          if (u.docChanged || u.selectionSet || u.startState.field(linkField) !== u.state.field(linkField)) o.onchange();
        }),
        bracketMatching(),
        indentUnit.of('  '),
        EditorState.tabSize.of(2),
        syntaxHighlighting(colours),
        look,
        wrong,
        placeholder(o.hint),
        slot.of(language(null)),
        sizeSlot.of(sized(o.size)),
        EditorView.contentAttributes.of({ 'aria-label': 'SQL', spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off' }),
        Prec.highest(
          keymap.of([
            {
              key: 'Mod-Enter',
              run: () => {
                o.onrun();
                return true;
              },
            },
            {
              key: 'Tab',
              run: (v) => {
                // What is on screen, also while the database's names are still on their way.
                if (!currentCompletions(v.state).length) return false;
                if (!selectedCompletion(v.state)) {
                  // A short word goes before a name that is the same.
                  const w = v.state.selection.main.empty ? wordAt(v.state, v.state.selection.main.head) : null;
                  if (w) {
                    put(v, w);
                    return true;
                  }
                  moveCompletionSelection(true)(v);
                }
                return acceptCompletion(v);
              },
            },
          ]),
        ),
        keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
      ],
    }),
  });
  view.dom.addEventListener('mouseleave', () => point(view, null));
  // The buttons are for a screen reader too; the numbers are not.
  view.dom.querySelector('.cm-gutters')?.removeAttribute('aria-hidden');
  view.dom.querySelector('.cm-lineNumbers')?.setAttribute('aria-hidden', 'true');
  return {
    text: () => view.state.doc.toString(),
    link: () => view.state.field(linkField),
    relink: (l) => view.dispatch({ effects: setLink.of(l), annotations: Transaction.addToHistory.of(false) }),
    load(text, link = null) {
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
        // A saved query is read from its start; a long line would be scrolled to its end.
        selection: { anchor: link ? 0 : text.length },
        effects: setLink.of(link),
        annotations: isolateHistory.of('full'),
        scrollIntoView: true,
      });
    },
    add(p) {
      view.dispatch({
        changes: p.changes,
        selection: { anchor: p.at },
        effects: [EditorView.scrollIntoView(p.at, { y: 'center' }), ...(view.state.field(linkField) ? [setLink.of(null)] : [])],
        annotations: isolateHistory.of('full'),
      });
    },
    go: (at) => view.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: 'center' }) }),
    chosen() {
      const text = view.state.doc.toString();
      const { from, to } = view.state.selection.main;
      const picked = text.slice(from, to);
      if (picked.trim()) {
        const lead = picked.length - picked.trimStart().length;
        const body = picked.trim();
        return { from: from + lead, to: from + lead + body.length, text: body };
      }
      const s = statementAt(text, view.state.selection.main.head, name, view.state.facet(parts));
      return s && { ...s, text: text.slice(s.from, s.to) };
    },
    mark(at, go = false) {
      const end = view.state.doc.length;
      const span = at && { from: Math.min(at.from, end), to: Math.min(at.to, end) };
      view.dispatch({ effects: setWrong.of(span), ...(go && span ? { selection: { anchor: span.from }, scrollIntoView: true } : {}) });
    },
    size: (s) => view.dispatch({ effects: sizeSlot.reconfigure(sized(s)) }),
    dialect(d) {
      if (d === name) return;
      name = d;
      view.dispatch({ effects: slot.reconfigure(language(d)) });
    },
    statements: () => view.state.facet(parts),
    show: (m) => view.dispatch({ effects: setMarks.of(m) }),
    focus: () => focusInPlace(view),
    destroy: () => view.destroy(),
  };
}
