/**
 * The SQL editor of a query tab (SKEIN-68): CodeMirror 6 with lang-sql, as Kairo's editor. A
 * chunk of its own: DatabaseTab loads it when the first database tab opens.
 */
import { acceptCompletion, autocompletion, currentCompletions, moveCompletionSelection, selectedCompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory } from '@codemirror/commands';
import { bracketMatching, HighlightStyle, indentUnit, syntaxHighlighting } from '@codemirror/language';
import { PostgreSQL, sql, type SQLDialect, SQLite, StandardSQL } from '@codemirror/lang-sql';
import { Compartment, EditorState, Prec, StateEffect, StateField, Transaction, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, drawSelection, EditorView, keymap, lineNumbers, placeholder } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import type { Names } from './names';
import { linked, linkField, setLink, type Link } from './sqlLink';
import { namePlace, type NamePlace } from './sqlNames';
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
  '&': { height: '100%', color: 'var(--text-primary)', backgroundColor: 'transparent', fontSize: '12px' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '19px', overflow: 'auto' },
  '.cm-content': { padding: '6px 0', caretColor: 'var(--text-primary)' },
  // The caret says where the keys go.
  '&.cm-focused .cm-content:focus-visible': { outline: 'none' },
  '.cm-line': { padding: '0 10px 0 6px' },
  // Long lines scroll under it, dimmed: the same look as the file editor's (app.css), in this one's colour.
  '.cm-gutters': { backgroundColor: 'color-mix(in srgb, var(--bg-code) 85%, transparent)', color: 'var(--text-secondary)', border: 'none', borderRight: '1px solid var(--border-divider)' },
  '.cm-lineNumbers .cm-gutterElement': { padding: '0 6px 0 10px', minWidth: '30px' },
  '.cm-cursor': { borderLeftColor: 'var(--text-primary)' },
  '.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    background: 'color-mix(in srgb, var(--accent) 40%, transparent)',
  },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'var(--bg-item-active)', color: 'inherit' },
  '.cm-placeholder': { color: 'var(--text-tertiary)' },
  // The statement Run takes, when there are several.
  '.cm-runs': { boxShadow: 'inset 2px 0 var(--accent-line)' },
  // A value's place, `{{ask:Label}}`.
  '.cm-value': { background: 'color-mix(in srgb, var(--accent) 16%, transparent)', borderRadius: '3px' },
  '.cm-tooltip': { background: 'var(--bg-raised)', color: 'var(--text-primary)', border: '1px solid var(--border-subtle)', borderRadius: '8px', boxShadow: 'var(--shadow-popover)' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'inherit', fontSize: '12px', padding: '4px' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': { display: 'flex', gap: '12px', alignItems: 'center', height: '26px', padding: '0 8px', borderRadius: '4px' },
  '.cm-tooltip-autocomplete ul li[aria-selected]': { background: 'var(--bg-item-sel)', color: 'var(--text-selected)' },
  '.cm-completionLabel': { fontFamily: 'var(--font-mono)' },
  '.cm-completionDetail': { marginLeft: 'auto', fontStyle: 'normal', opacity: '0.75' },
  '.cm-wrong': { textDecoration: 'underline wavy var(--group-prod)', textUnderlineOffset: '3px' },
});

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

/** A line down the side of the statement under the caret. */
function runs(dialect: string | null): Extension {
  const find = (s: EditorState): DecorationSet => {
    const text = s.doc.toString();
    if (statements(text, dialect).length < 2) return Decoration.none;
    const at = statementAt(text, s.selection.main.head, dialect);
    if (!at) return Decoration.none;
    const out = [];
    for (let n = s.doc.lineAt(at.from).number; n <= s.doc.lineAt(at.to).number; n++) out.push(Decoration.line({ class: 'cm-runs' }).range(s.doc.line(n).from));
    return Decoration.set(out);
  };
  return StateField.define<DecorationSet>({
    create: find,
    update: (d, tr) => (tr.docChanged || tr.selection ? find(tr.state) : d),
    provide: (f) => EditorView.decorations.from(f),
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
  link(): Link | null;
  /** The text was saved to its query's file, or the file was renamed: not an edit. */
  relink(link: Link | null): void;
  /** What Run takes: the selected text, or the statement under the caret. */
  chosen(): (Span & { text: string }) | null;
  /** Marks a place, and with `go` puts the caret there. */
  mark(at: Span | null, go?: boolean): void;
  dialect(name: string | null): void;
  focus(): void;
  destroy(): void;
}

export interface Options {
  hint: string;
  onrun: () => void;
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
  let name: string | null = null;
  const language = (d: string | null): Extension => [sql({ dialect: DIALECTS[d ?? ''] ?? StandardSQL }), runs(d), values(d)];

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
  const view = new EditorView({
    parent,
    state: EditorState.create({
      extensions: [
        lineNumbers(),
        history(),
        linked,
        drawSelection(),
        // The saved queries' short words and the database's names; nothing chosen until Tab or the
        // arrows say so: Enter stays a new line. No delay before a choice counts: it is always the
        // user's own, and a Tab too early would indent.
        autocompletion({ override: [complete, named], selectOnOpen: false, icons: false, interactionDelay: 0 }),
        EditorView.updateListener.of((u) => {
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
    chosen() {
      const text = view.state.doc.toString();
      const { from, to } = view.state.selection.main;
      const picked = text.slice(from, to);
      if (picked.trim()) {
        const lead = picked.length - picked.trimStart().length;
        const body = picked.trim();
        return { from: from + lead, to: from + lead + body.length, text: body };
      }
      const s = statementAt(text, view.state.selection.main.head, name);
      return s && { ...s, text: text.slice(s.from, s.to) };
    },
    mark(at, go = false) {
      const end = view.state.doc.length;
      const span = at && { from: Math.min(at.from, end), to: Math.min(at.to, end) };
      view.dispatch({ effects: setWrong.of(span), ...(go && span ? { selection: { anchor: span.from }, scrollIntoView: true } : {}) });
    },
    dialect(d) {
      if (d === name) return;
      name = d;
      view.dispatch({ effects: slot.reconfigure(language(d)) });
    },
    focus: () => focusInPlace(view),
    destroy: () => view.destroy(),
  };
}
