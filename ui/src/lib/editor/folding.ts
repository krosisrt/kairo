/**
 * Code folding.
 *
 * A gutter beside the line numbers marks each block that folds with what it
 * is — ƒ a function, C a class (struct, interface, impl, …), ↻ a loop — and
 * turns into ▾ under the pointer, ▸ once folded. Other blocks (an `if`, a
 * literal) show ▾ only while the gutter is hovered, so the column stays quiet.
 *
 * Fold ranges come from the syntax tree. Languages without one — the legacy
 * modes, logs, plain text — fold by indentation instead.
 */
import { RangeSet, RangeSetBuilder, type EditorState, type Extension } from '@codemirror/state';
import {
  Decoration, EditorView, GutterMarker, ViewPlugin, gutter, keymap, type Command, type DecorationSet,
  type KeyBinding, type ViewUpdate,
} from '@codemirror/view';
import {
  StreamLanguage, codeFolding, ensureSyntaxTree, foldAll, foldEffect, foldKeymap, foldService, foldable,
  foldedRanges, language, syntaxTree, unfoldAll, unfoldEffect,
} from '@codemirror/language';

export type BlockKind = 'function' | 'class' | 'loop' | 'block';

const GLYPH: Record<BlockKind, string> = { function: 'ƒ', class: 'C', loop: '↻', block: '' };
/** What a marker folds, for its tooltip: the glyph alone doesn't say. */
const KIND_NAME: Record<BlockKind, string> = {
  function: 'function', class: 'type (class, struct, enum…)', loop: 'loop', block: 'block',
};

// Lezer node names across the grammars (FunctionDefinition, MethodDeclaration,
// ArrowFunction, FunctionItem, FuncLit; ClassBody, StructItem, ImplItem;
// ForStatement, WhileExpression, LoopExpression, EnhancedForStatement, …).
const FUNCTION = /Function|Method|Arrow|Lambda|Constructor|Closure|^Func(Decl|Lit)/;
const CLASS = /^(Class|Struct|Interface|Enum|Trait|Impl|Namespace|Record|Union)|(Class|Struct|Interface|Enum|Trait|Impl)(Declaration|Definition|Item|Spec|Type|Body|Specifier)$/;
const LOOP = /^(Enhanced)?(For|Foreach|While|Do|Loop|Repeat)(Range|In|Of)?(Statement|Expression|Loop|Stmt)?$/;

/** What the block starting on this line is: the outermost construct that starts there. */
export function blockKind(state: EditorState, lineFrom: number, lineTo: number): BlockKind {
  let kind: BlockKind = 'block';
  let node = syntaxTree(state).resolveInner(lineTo, -1);
  while (node.from >= lineFrom) {
    const name = node.type.name;
    if (FUNCTION.test(name)) kind = 'function';
    else if (CLASS.test(name)) kind = 'class';
    else if (LOOP.test(name)) kind = 'loop';
    if (!node.parent) break;
    node = node.parent;
  }
  return kind;
}

class FoldMarker extends GutterMarker {
  constructor(readonly open: boolean, readonly kind: BlockKind) {
    super();
  }

  eq(other: GutterMarker): boolean {
    return other instanceof FoldMarker && other.open === this.open && other.kind === this.kind;
  }

  toDOM(): Node {
    const el = document.createElement('span');
    el.className = `cm-fold-marker cm-fold-${this.kind}${this.open ? '' : ' cm-folded'}`;
    el.title = `${this.open ? 'Fold' : 'Unfold'} this ${KIND_NAME[this.kind]}`;
    const icon = document.createElement('span');
    icon.className = 'cm-fold-icon';
    icon.textContent = this.open ? GLYPH[this.kind] : '▸';
    const chevron = document.createElement('span');
    chevron.className = 'cm-fold-chevron';
    chevron.textContent = this.open ? '▾' : '▸';
    el.append(icon, chevron);
    return el;
  }
}

const MARKERS = new Map<string, FoldMarker>();
function marker(open: boolean, kind: BlockKind): FoldMarker {
  const key = `${open}:${kind}`;
  let m = MARKERS.get(key);
  if (!m) MARKERS.set(key, (m = new FoldMarker(open, kind)));
  return m;
}

/** The folded range starting on a line, if it is folded. */
function foldedAt(state: EditorState, from: number, to: number): { from: number; to: number } | null {
  let found: { from: number; to: number } | null = null;
  foldedRanges(state).between(from, to, (a, b) => {
    if (!found || found.from > a) found = { from: a, to: b };
  });
  return found;
}

const foldMarkers = ViewPlugin.fromClass(
  class {
    markers: RangeSet<GutterMarker>;

    constructor(view: EditorView) {
      this.markers = this.build(view);
    }

    update(u: ViewUpdate) {
      if (
        u.docChanged || u.viewportChanged
        || u.startState.facet(language) !== u.state.facet(language)
        || foldedRanges(u.startState) !== foldedRanges(u.state)
        || syntaxTree(u.startState) !== syntaxTree(u.state)
      ) {
        this.markers = this.build(u.view);
      }
    }

    build(view: EditorView): RangeSet<GutterMarker> {
      const b = new RangeSetBuilder<GutterMarker>();
      const { state } = view;
      for (const line of view.viewportLineBlocks) {
        const folded = foldedAt(state, line.from, line.to);
        if (folded) b.add(line.from, line.from, marker(false, blockKind(state, line.from, line.to)));
        else if (foldable(state, line.from, line.to)) b.add(line.from, line.from, marker(true, blockKind(state, line.from, line.to)));
      }
      return b.finish();
    }
  },
);

/** A folded line gets a tint across the row, to tell it from the lines around it. */
const foldedLineMark = Decoration.line({ class: 'cm-foldedLine' });
const foldedLines = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = this.build(view);
    }

    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged || foldedRanges(u.startState) !== foldedRanges(u.state)) {
        this.decorations = this.build(u.view);
      }
    }

    build(view: EditorView): DecorationSet {
      const b = new RangeSetBuilder<Decoration>();
      const { from, to } = view.viewport;
      let last = -1;
      foldedRanges(view.state).between(from, to, (start) => {
        const line = view.state.doc.lineAt(start);
        if (line.from !== last) b.add(line.from, line.from, foldedLineMark);
        last = line.from;
      });
      return b.finish();
    }
  },
  { decorations: (p) => p.decorations },
);

const foldGutter = gutter({
  class: 'cm-foldGutter',
  markers: (view) => view.plugin(foldMarkers)?.markers ?? RangeSet.empty,
  initialSpacer: () => marker(true, 'function'),
  domEventHandlers: {
    click(view, line) {
      const folded = foldedAt(view.state, line.from, line.to);
      if (folded) {
        view.dispatch({ effects: unfoldEffect.of(folded) });
        return true;
      }
      const range = foldable(view.state, line.from, line.to);
      if (range) {
        view.dispatch({ effects: foldEffect.of(range) });
        return true;
      }
      return false;
    },
  },
});

/** Longest block indentation folding looks for; a longer one doesn't fold. */
const INDENT_SCAN_MAX = 20_000;

const indentWidth = (text: string) => {
  let n = 0;
  for (const ch of text) {
    if (ch === ' ') n++;
    else if (ch === '\t') n += 4;
    else break;
  }
  return n;
};

/** Where there's no syntax tree to fold by: a line and the more-indented lines after it. */
const indentFolding = foldService.of((state, lineStart) => {
  const lang = state.facet(language);
  if (lang && !(lang instanceof StreamLanguage)) return null; // the syntax tree folds
  const line = state.doc.lineAt(lineStart);
  if (!line.text.trim()) return null;
  const indent = indentWidth(line.text);
  let end = -1;
  const last = Math.min(state.doc.lines, line.number + INDENT_SCAN_MAX);
  for (let n = line.number + 1; n <= state.doc.lines; n++) {
    if (n > last) return null;
    const l = state.doc.line(n);
    if (!l.text.trim()) continue;
    if (indentWidth(l.text) <= indent) break;
    end = l.to;
  }
  return end > line.to ? { from: line.to, to: end } : null;
});

/** Fold every block at nesting level `level` (1 = top level), unfolding the rest. */
export function foldToLevel(level: number): Command {
  return (view) => {
    const state = view.state;
    if (state.doc.lines > 200_000) return false;
    ensureSyntaxTree(state, state.doc.length, 500);
    unfoldAll(view);
    const effects = [];
    const open: number[] = []; // ends of the blocks around the current line
    for (let n = 1; n <= state.doc.lines; n++) {
      const line = state.doc.line(n);
      while (open.length && line.from > open[open.length - 1]) open.pop();
      const range = foldable(state, line.from, line.to);
      if (!range) continue;
      if (open.length + 1 === level) effects.push(foldEffect.of(range));
      open.push(range.to);
    }
    if (effects.length) view.dispatch({ effects });
    return true;
  };
}

/**
 * ⌥⌘[ / ⌥⌘] fold and unfold; ⌥⌘0 / ⌥⌘J all; ⌥⌘1–5 to a level. (They were
 * ⌘K chords, until ⌘K became the search field's key.)
 */
export const foldingKeymap: KeyBinding[] = [
  ...foldKeymap,
  { key: 'Mod-Alt-0', run: foldAll },
  { key: 'Mod-Alt-j', run: unfoldAll },
  ...[1, 2, 3, 4, 5].map((n) => ({ key: `Mod-Alt-${n}`, run: foldToLevel(n) })),
];

let built: Extension | null = null;

/** Folding, with its gutter, its keys and the folded-line tint (built once, so switching tabs keeps it). */
export function folding(): Extension {
  return (built ??= [
    keymap.of(foldingKeymap),
    foldedLines,
    codeFolding({
      preparePlaceholder: (state, range) => {
        // A range ending at the very start of a line hides nothing of that line.
        const end = state.doc.lineAt(range.to);
        const last = end.from === range.to && end.number > 1 ? end.number - 1 : end.number;
        return last - state.doc.lineAt(range.from).number;
      },
      placeholderDOM: (_view, onclick, lines: number) => {
        const el = document.createElement('span');
        el.className = 'cm-foldPlaceholder';
        el.textContent = `⋯ ${lines} line${lines === 1 ? '' : 's'}`;
        el.title = 'Unfold';
        el.onclick = onclick;
        return el;
      },
    }),
    indentFolding,
    foldMarkers,
    foldGutter,
  ]);
}
