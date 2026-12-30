<script module lang="ts">
  import type { EditorState as State, StateEffect as Effect, Text as DocText } from '@codemirror/state';

  /**
   * Each tab's editor state — undo history, selection, scroll — kept while the
   * tab is open, so switching away and back loses none of it. Keyed by tab id.
   */
  const saved = new Map<string, { state: State; scroll: Effect<unknown> }>();

  /** Drop the saved states of tabs that have closed. */
  export function forgetEditorStates(openTabIds: Set<string>): void {
    for (const id of saved.keys()) if (!openTabIds.has(id)) saved.delete(id);
  }

  /** A name in the document: its text and where it is (line from 1, UTF-16 column). */
  export interface Word {
    text: string;
    from: number;
    to: number;
    line: number;
    col: number;
  }

  export interface ToolSelection {
    /** The main selection's text ('' when it is a cursor). */
    text: string;
    from: number;
    to: number;
    head: number;
    /** The line the cursor is on. */
    line: { text: string; from: number; to: number; number: number };
    /** Whole lines the selection touches. */
    lines: { from: number; to: number };
  }
</script>

<script lang="ts">
  import { held, isMac } from '$lib/shortcuts';
  /**
   * The source editor: CodeMirror 6 around one document.
   *
   * The text lives in the document store (one buffer per file, shared by every
   * tab showing it); this component edits it in place and follows changes made
   * elsewhere (another pane on the same file, a reload from disk).
   */
  import { onMount, untrack } from 'svelte';
  import {
    Annotation, Compartment, EditorSelection, EditorState, StateEffect, StateField, Transaction, type Extension,
  } from '@codemirror/state';
  import {
    Decoration, EditorView, keymap, lineNumbers, drawSelection, dropCursor, rectangularSelection, layer,
    RectangleMarker, ViewPlugin, type DecorationSet,
  } from '@codemirror/view';
  import { cursorMatchingBracket, history, undo as cmUndo } from '@codemirror/commands';
  import { TEXT_KEYS } from '$lib/editor/textKeys';
  import {
    bracketMatching, ensureSyntaxTree, foldEffect, foldable, foldedRanges, indentUnit, indentOnInput, syntaxHighlighting,
  } from '@codemirror/language';
  import { highlightSelectionMatches } from '@codemirror/search';
  import { snippet } from '@codemirror/autocomplete';
  import { keepScrollOnFocus } from '$lib/focusInPlace';
  import { blockPlacement } from '$lib/components/placement';
  import { folding } from '$lib/editor/folding';
  import { steadyLongLines } from '$lib/editor/longLines';
  import { traceLinks, traceLinkAt, type TraceLink } from '$lib/editor/traceLinks';
  import { loadLanguage } from '$lib/editor/languages';
  import { asShown, editBetween, lineEndOf } from '$lib/editor/lineEnds';
  import { kairoHighlightStyle } from '$lib/editor/highlight';
  import {
    decorations, setDecoConfig, findHits, findScope, setFindScope, decoConfig, LONG_LINE, type DecoConfig, type Hit,
  } from '$lib/editor/decorations';
  import { clipOf, clipStillThere, type Clip } from '$lib/editMenu';

  interface Props {
    /** The tab being shown: its editor state is kept per tab. */
    tabId: string | null;
    text: string;
    readOnly: boolean;
    /** A `langDetect` name, or null for plain text. */
    language: string | null;
    fileName: string;
    fontSize: number;
    /** Line height in pixels. */
    rowHeight: number;
    tabSize: number;
    wrap: boolean;
    syntaxHighlight: boolean;
    deco: DecoConfig;
    /** Typed here: `read` gives the whole text after this change, now or later; `length` is about how long it is. */
    onChange: (read: () => string, length: number) => void;
    /** What was typed has to be handed over now: another tab comes, or the keyboard goes elsewhere. */
    onLeave?: () => void;
    onBlur?: () => void;
    /** Find hits changed: how many, which lines (0-based) have one, the current one's line. */
    onHits?: (h: { count: number; lines: number[]; currentLine: number }) => void;
    /** The scrolling element, for the minimap. */
    scrollEl?: HTMLElement;
    /** Names are links to their definitions: ⌘-hover underlines one, ⌘-click follows it. */
    codeLinks?: boolean;
    onDefinition?: (word: Word) => void;
    /** Right-click: where, the selection or the word there (the cursor moves to it first), and a trace link there. */
    onContextMenu?: (at: { x: number; y: number }, word: Word | null, link: TraceLink | null) => void;
    /** ⌘-click on a path in a stack trace or compiler message. */
    onTraceLink?: (link: TraceLink) => void;
    /** The cursor moved to another line (from 1). */
    onCursorLine?: (line: number) => void;
    /** The fold gutter and fold keys. */
    codeFolding?: boolean;
    /** Lines (from 1) to fold when this tab's document is first shown (saved with the layout). */
    folds?: number[];
    /** ⌥⌘-click: inspect the value there (the toolbox). */
    onInspectClick?: (pos: number, at: { x: number; y: number }) => void;
    /** The value-hints extension, or null when they are off. */
    hints?: Extension | null;
    /** The show-invisible-characters extension, or null when it is off. */
    invisibles?: Extension | null;
    /** Which lines are folded, when that changes. */
    onFolds?: (lines: number[]) => void;
    /** Lines of the file before the text shown (a followed log's tail, OCU-40): the gutter
     *  numbers lines from the file's first line. */
    lineBase?: number;
  }

  let {
    tabId, text, readOnly, language, fileName, fontSize, rowHeight, tabSize, wrap, syntaxHighlight,
    deco, onChange, onLeave, onBlur, onHits, scrollEl = $bindable(), codeLinks = false, onDefinition, onContextMenu,
    onCursorLine, codeFolding = true, onTraceLink, folds, onFolds, onInspectClick, hints = null, invisibles = null,
    lineBase = 0,
  }: Props = $props();

  let host: HTMLDivElement;
  let view: EditorView | null = null;

  /** On a Mac, ⌃-click is a right-click: WebKit opens the menu for it. */

  /** Marks transactions that bring in text changed elsewhere (not to be echoed back). */
  const external = Annotation.define<boolean>();

  const langSlot = new Compartment();
  const numbersSlot = new Compartment();
  /** The gutter's line numbers, from `base + 1` (OCU-40). */
  const numbersFrom = (base: number): Extension =>
    base > 0 ? lineNumbers({ formatNumber: (n) => String(n + base) }) : lineNumbers();
  const highlightSlot = new Compartment();
  const wrapSlot = new Compartment();
  const tabSlot = new Compartment();
  const readOnlySlot = new Compartment();
  const fontSlot = new Compartment();
  const foldSlot = new Compartment();
  const wordMatchSlot = new Compartment();
  const hintsSlot = new Compartment();
  const invisSlot = new Compartment();

  /**
   * The other places the name at the cursor (or the selected word) appears.
   * Off until the user first moves the cursor or edits: a freshly opened file
   * has its cursor at 1:1, and in a log that word (the year) is on every line,
   * so every line would light up on open.
   */
  const wordMatches = (aroundCursor: boolean) =>
    highlightSelectionMatches({ highlightWordAroundCursor: aroundCursor, wholeWords: true, minSelectionLength: 2 });

  /** The grammar loaded for the current language. */
  let loaded: { language: string | null; ext: Extension | null } = { language: null, ext: null };
  /** The text this editor last sent out or took in: its document, with the file's own line endings. */
  let lastText = '';
  /** The editor's text that `lastText` was read from: another one, and something was typed since. */
  let lastDoc: DocText | null = null;
  /** The line ending of the file shown, for the text sent out (the document has only `\n`). */
  let lineEnd: '\r\n' | '\n' = '\n';
  /** The tab whose state the view holds. */
  let shownTab: string | null = null;

  /**
   * A faint box around a block (rectangular) selection: ranges with text on
   * consecutive lines. Extra cursors from ⌥-click select nothing, so get none.
   */
  const blockOutline = layer({
    above: false,
    class: 'cm-blockOutlineLayer',
    update: (u) => u.selectionSet || u.docChanged || u.viewportChanged || u.geometryChanged,
    markers(view) {
      const ranges = view.state.selection.ranges;
      if (ranges.length < 2 || ranges.filter((r) => !r.empty).length < 2) return [];
      const lines = ranges.map((r) => view.state.doc.lineAt(r.head).number).sort((a, b) => a - b);
      if (lines.some((n, i) => i > 0 && n !== lines[i - 1] + 1)) return [];
      let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
      for (const r of ranges) {
        if (r.empty) continue;
        for (const m of RectangleMarker.forRange(view, 'cm-blockOutline', r)) {
          left = Math.min(left, m.left);
          right = Math.max(right, m.left + (m.width ?? 0));
          top = Math.min(top, m.top);
          bottom = Math.max(bottom, m.top + m.height);
        }
      }
      if (!Number.isFinite(left) || right <= left) return [];
      return [new RectangleMarker('cm-blockOutline', left - 1, top - 1, right - left + 2, bottom - top + 2)];
    },
  });

  // ── Names as links (⌘-hover, ⌘-click) ─────────────────────────────────────

  const setLink = StateEffect.define<{ from: number; to: number } | null>();
  const linkMark = Decoration.mark({ class: 'cm-defLink' });
  const linkField = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(deco, tr) {
      for (const e of tr.effects) {
        if (e.is(setLink)) return e.value ? Decoration.set([linkMark.range(e.value.from, e.value.to)]) : Decoration.none;
      }
      return tr.docChanged ? Decoration.none : deco;
    },
    provide: (f) => EditorView.decorations.from(f),
  });

  /** The word at a point on the text, if the point is on one. */
  function wordAtCoords(v: EditorView, x: number, y: number): { from: number; to: number } | null {
    const pos = v.posAtCoords({ x, y }, false);
    if (pos == null) return null;
    const w = v.state.wordAt(pos);
    return w && !w.empty ? { from: w.from, to: w.to } : null;
  }

  /**
   * While ⌘ (Ctrl on Linux) is held: the trace links show (a class on the editor), and the name
   * under the pointer is underlined as a link to its definition.
   */
  const linkHover = ViewPlugin.define((v) => {
    let x = -1, y = -1;
    let shown: { from: number; to: number } | null = null;
    const show = (meta: boolean) => {
      v.dom.classList.toggle('cm-cmdHeld', meta);
      const pos = x >= 0 ? v.posAtCoords({ x, y }, false) : null;
      const onTrace = pos != null && !!traceLinkAt(v, pos);
      const next = meta && codeLinks && x >= 0 && !onTrace ? wordAtCoords(v, x, y) : null;
      if (next?.from === shown?.from && next?.to === shown?.to) return;
      shown = next;
      v.dispatch({ effects: setLink.of(next) });
    };
    const onMove = (e: MouseEvent) => { x = e.clientX; y = e.clientY; show(held(e)); };
    const onLeave = () => { x = -1; show(false); };
    const onKey = (e: KeyboardEvent) => { if (e.key === (isMac ? 'Meta' : 'Control')) show(e.type === 'keydown'); };
    const onBlur = () => show(false);
    v.dom.addEventListener('mousemove', onMove);
    v.dom.addEventListener('mouseleave', onLeave);
    window.addEventListener('keydown', onKey);
    window.addEventListener('keyup', onKey);
    window.addEventListener('blur', onBlur);
    return {
      destroy() {
        v.dom.removeEventListener('mousemove', onMove);
        v.dom.removeEventListener('mouseleave', onLeave);
        window.removeEventListener('keydown', onKey);
        window.removeEventListener('keyup', onKey);
        window.removeEventListener('blur', onBlur);
      },
    };
  });

  function wordInfo(state: EditorState, from: number, to: number): Word {
    const line = state.doc.lineAt(from);
    return { text: state.sliceDoc(from, to), from, to, line: line.number, col: from - line.from };
  }

  const fontTheme = (size: number, row: number) =>
    EditorView.theme({
      '&': { fontSize: `${size}px` },
      '.cm-scroller': { lineHeight: `${row}px` },
    });

  function slots(): Extension[] {
    return [
      langSlot.of(loaded.language === language && loaded.ext ? loaded.ext : []),
      highlightSlot.of(syntaxHighlight ? syntaxHighlighting(kairoHighlightStyle) : []),
      wrapSlot.of(wrap ? EditorView.lineWrapping : []),
      tabSlot.of([EditorState.tabSize.of(tabSize), indentUnit.of(' '.repeat(Math.max(1, tabSize)))]),
      readOnlySlot.of(EditorState.readOnly.of(readOnly)),
      fontSlot.of(fontTheme(fontSize, rowHeight)),
      foldSlot.of(codeFolding ? folding() : []),
      hintsSlot.of(hints ?? []),
      invisSlot.of(invisibles ?? []),
    ];
  }

  /** Bring a restored state's settings up to date (they may have changed meanwhile). */
  function reconfigure(): void {
    view?.dispatch({
      effects: [
        langSlot.reconfigure(loaded.language === language && loaded.ext ? loaded.ext : []),
        highlightSlot.reconfigure(syntaxHighlight ? syntaxHighlighting(kairoHighlightStyle) : []),
        tabSlot.reconfigure([EditorState.tabSize.of(tabSize), indentUnit.of(' '.repeat(Math.max(1, tabSize)))]),
        readOnlySlot.reconfigure(EditorState.readOnly.of(readOnly)),
        fontSlot.reconfigure(fontTheme(fontSize, rowHeight)),
        foldSlot.reconfigure(codeFolding ? folding() : []),
        hintsSlot.reconfigure(hints ?? []),
        invisSlot.reconfigure(invisibles ?? []),
        numbersSlot.reconfigure(numbersFrom(lineBase)),
        setDecoConfig.of(deco),
      ],
    });
    applyWrap();
  }

  /**
   * Wrap on or off. With a very long line in view, wrapping starts from a new view of the same state:
   * turned on in place, CodeMirror takes the line to be as high as it was on one row, so all of it
   * fits, and draws it whole. For one of 8 MB that was 13 seconds and 2.5 GB.
   */
  function applyWrap(): void {
    if (!view || (wrapSlot.get(view.state) === EditorView.lineWrapping) === wrap) return;
    const effects = wrapSlot.reconfigure(wrap ? EditorView.lineWrapping : []);
    if (!wrap || !view.viewportLineBlocks.some((b) => b.length > LONG_LINE)) {
      view.dispatch({ effects });
      return;
    }
    const el = view.scrollDOM;
    const at = el.getBoundingClientRect();
    const gutters = el.querySelector<HTMLElement>('.cm-gutters')?.offsetWidth ?? 0;
    const top = el.scrollTop || el.scrollLeft ? view.posAtCoords({ x: at.left + gutters + 8, y: at.top + 4 }, false) : 0;
    view.setState(view.state.update({ effects }).state);
    if (top) view.dispatch({ effects: EditorView.scrollIntoView(top, { y: 'start' }) });
  }

  function reportHits(state: EditorState): void {
    if (!onHits) return;
    const hits = state.field(findHits);
    const cfg = state.field(decoConfig);
    const lines: number[] = [];
    let last = -1;
    for (const h of hits) {
      const n = state.doc.lineAt(h.from).number - 1;
      if (n !== last) lines.push(n);
      last = n;
    }
    const cur = hits[cfg.current];
    onHits({ count: hits.length, lines, currentLine: cur ? state.doc.lineAt(cur.from).number - 1 : -1 });
  }

  // ── Folds kept across relaunches ───────────────────────────────────────────
  /** Folds to restore once the grammar (which fold ranges come from) has loaded. */
  let pendingFolds: number[] | null = null;
  let lastFolds = '';

  function foldLines(state: EditorState): number[] {
    const lines: number[] = [];
    foldedRanges(state).between(0, state.doc.length, (from) => {
      lines.push(state.doc.lineAt(from).number);
    });
    return lines;
  }

  function reportFolds(state: EditorState): void {
    const lines = foldLines(state);
    const key = lines.join(',');
    if (key === lastFolds) return;
    lastFolds = key;
    onFolds?.(lines);
  }

  function applyPendingFolds(): void {
    if (!view || !pendingFolds?.length || !codeFolding) return;
    const state = view.state;
    ensureSyntaxTree(state, state.doc.length, 300);
    const effects = [];
    for (const n of pendingFolds) {
      if (n > state.doc.lines) continue;
      const line = state.doc.line(n);
      const range = foldable(state, line.from, line.to);
      if (range) effects.push(foldEffect.of(range));
    }
    pendingFolds = null;
    if (effects.length) view.dispatch({ effects });
  }

  let lastCursorLine = -1;
  function reportCursor(state: EditorState): void {
    const line = state.doc.lineAt(state.selection.main.head).number;
    if (line === lastCursorLine) return;
    lastCursorLine = line;
    onCursorLine?.(line);
  }

  function createState(doc: string): EditorState {
    let wordMatchOn = false;
    return EditorState.create({
      doc,
      extensions: [
        decorations(deco),
        numbersSlot.of(numbersFrom(lineBase)),
        history(),
        drawSelection(),
        dropCursor(),
        indentOnInput(),
        // Several cursors / ranges at once (CodeMirror allows one by default).
        // As in VS Code on the Mac: ⌥-click adds a cursor and ⇧⌥-drag selects
        // a rectangle; ⌘-click is kept for go-to-definition.
        EditorState.allowMultipleSelections.of(true),
        EditorView.clickAddsSelectionRange.of((e) => e.altKey && !e.shiftKey),
        rectangularSelection({ eventFilter: (e) => e.altKey && e.shiftKey }),
        blockOutline,
        traceLinks,
        wordMatchSlot.of(wordMatches(false)),
        bracketMatching(),
        linkField,
        linkHover,
        keymap.of(TEXT_KEYS),
        ...slots(),
        EditorView.updateListener.of((u) => {
          if (u.docChanged && !u.transactions.some((tr) => tr.annotation(external))) {
            // CodeMirror's texts never change: read later, it is still this one.
            const doc = u.state.doc, end = lineEnd;
            onChange(() => {
              const now = doc.sliceString(0, doc.length, end);
              if (view?.state.doc === doc) { lastText = now; lastDoc = doc; }
              return now;
            }, doc.length);
          }
          if (u.selectionSet || u.docChanged) reportCursor(u.state);
          if (!wordMatchOn && u.transactions.some((tr) => tr.isUserEvent('select') || tr.isUserEvent('input'))) {
            wordMatchOn = true;
            const v = u.view;
            const doc = u.state.doc;
            // Not from inside an update: dispatch once this one has finished,
            // unless the view has meanwhile switched to another document.
            queueMicrotask(() => {
              if (v.state.doc === doc) v.dispatch({ effects: wordMatchSlot.reconfigure(wordMatches(true)) });
            });
          }
          if (foldedRanges(u.startState) !== foldedRanges(u.state)) reportFolds(u.state);
          if (u.startState.field(findHits) !== u.state.field(findHits)
              || u.startState.field(decoConfig).current !== u.state.field(decoConfig).current) {
            reportHits(u.state);
          }
        }),
        EditorView.domEventHandlers({
          blur: () => { onLeave?.(); onBlur?.(); },
          mousedown: (e, v) => {
            // ⌃-click opens the menu (contextmenu, below). Not a click as well: CodeMirror would
            // start a mouse selection, and its mouse-up, arriving before the menu shows, collapses
            // the selection the menu is for (OCU-54).
            if (isMac && e.button === 0 && e.ctrlKey) {
              e.preventDefault();
              v.focus();
              return true;
            }
            // ⌥⌘-click: inspect the value under the pointer (⌥-click alone adds a cursor).
            if (e.button === 0 && held(e) && e.altKey && !e.shiftKey && onInspectClick) {
              const pos = v.posAtCoords({ x: e.clientX, y: e.clientY }, false);
              if (pos == null) return false;
              e.preventDefault();
              v.dispatch({ selection: { anchor: pos } });
              onInspectClick(pos, { x: e.clientX, y: e.clientY });
              return true;
            }
            if (e.button !== 0 || !held(e) || e.altKey || e.shiftKey) return false;
            // A path in a trace first, then a name.
            const pos = v.posAtCoords({ x: e.clientX, y: e.clientY }, false);
            const link = pos != null ? traceLinkAt(v, pos) : null;
            if (link && onTraceLink) {
              e.preventDefault();
              onTraceLink(link);
              return true;
            }
            if (!codeLinks || !onDefinition) return false;
            const w = wordAtCoords(v, e.clientX, e.clientY);
            if (!w) return false;
            e.preventDefault();
            v.dispatch({ selection: { anchor: w.from }, effects: setLink.of(null) });
            onDefinition(wordInfo(v.state, w.from, w.to));
            return true;
          },
          contextmenu: (e, v) => {
            if (!onContextMenu) return false;
            e.preventDefault();
            const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
            const sel = v.state.selection.main;
            // Right-clicking outside the selection moves the cursor there, as in other editors.
            if (pos != null && (pos < sel.from || pos > sel.to)) v.dispatch({ selection: { anchor: pos } });
            // The menu's Paste is the system's: it goes to what has the focus.
            v.focus();
            const link = pos != null ? traceLinkAt(v, pos) : null;
            onContextMenu({ x: e.clientX, y: e.clientY }, wordUnderCursor(v.state), link);
            return true;
          },
        }),
      ],
    });
  }

  /** Show `id`'s document: its saved state when the text still matches, else a fresh one. */
  function showTab(id: string | null, doc: string): void {
    if (!view) return;
    onLeave?.();
    doc = text; // the same document in another tab: what was just handed over
    if (shownTab) saved.set(shownTab, { state: view.state, scroll: view.scrollSnapshot() });
    const keep = id ? saved.get(id) : undefined;
    if (keep && keep.state.doc.toString() === asShown(doc)) {
      view.setState(keep.state);
      reconfigure();
      // Find in selection belongs to the find bar of the moment, not to the tab.
      if (keep.state.field(findScope)) view.dispatch({ effects: setFindScope.of(null) });
      view.dispatch({ effects: keep.scroll });
      pendingFolds = null;
    } else {
      view.setState(createState(doc));
      // A tab shown for the first time since launch: its saved folds.
      pendingFolds = untrack(() => folds) ?? null;
      if (loaded.language === language) applyPendingFolds();
    }
    lastFolds = foldLines(view.state).join(',');
    shownTab = id;
    lastText = doc;
    lastDoc = view.state.doc;
    lineEnd = lineEndOf(doc);
    reportHits(view.state);
    lastCursorLine = -1;
    reportCursor(view.state);
  }

  /** Apply text changed elsewhere as the smallest edit, so cursors elsewhere stay put. */
  function takeExternal(next: string): void {
    if (!view) return;
    if (view.state.doc !== lastDoc) lastText = view.state.doc.sliceString(0, view.state.doc.length, lineEnd);
    const changes = editBetween(lastText, next, view.state.doc.length);
    // Only added to (a followed log): its line endings are known.
    if (!lastText || !next.startsWith(lastText)) lineEnd = lineEndOf(next);
    lastText = next;
    view.dispatch({ changes, annotations: [external.of(true), Transaction.addToHistory.of(false)] });
    lastDoc = view.state.doc;
  }

  onMount(() => {
    view = new EditorView({ parent: host, state: createState(text) });
    keepScrollOnFocus(view);
    steadyLongLines(view);
    pendingFolds = folds ?? null;
    shownTab = tabId;
    lastText = text;
    lastDoc = view.state.doc;
    lineEnd = lineEndOf(text);
    scrollEl = view.scrollDOM;
    reportHits(view.state);
    return () => {
      onLeave?.();
      if (view && shownTab) saved.set(shownTab, { state: view.state, scroll: view.scrollSnapshot() });
      view?.destroy();
      view = null;
    };
  });

  // Another tab (or another file) — first, so the text check below sees it done.
  $effect(() => {
    const id = tabId;
    if (!view || id === shownTab) return;
    untrack(() => showTab(id, text));
  });

  // Text changed outside this editor: another pane, or a reload from disk.
  $effect(() => {
    const next = text;
    if (!view || next === lastText) return;
    untrack(() => takeExternal(next));
  });

  // The grammar, fetched on first use.
  $effect(() => {
    const lang = language;
    const name = fileName;
    if (!view) return;
    if (loaded.language === lang && loaded.ext) {
      view.dispatch({ effects: langSlot.reconfigure(loaded.ext) });
      return;
    }
    let cancelled = false;
    view.dispatch({ effects: langSlot.reconfigure([]) });
    loadLanguage(lang, name).then((ext) => {
      if (cancelled || !view) return;
      loaded = { language: lang, ext };
      view.dispatch({ effects: langSlot.reconfigure(ext ?? []) });
      applyPendingFolds();
    });
    return () => { cancelled = true; };
  });

  $effect(() => {
    const ext = syntaxHighlight ? syntaxHighlighting(kairoHighlightStyle) : [];
    view?.dispatch({ effects: highlightSlot.reconfigure(ext) });
  });
  $effect(() => {
    void wrap;
    untrack(applyWrap);
  });
  $effect(() => {
    const ext = [EditorState.tabSize.of(tabSize), indentUnit.of(' '.repeat(Math.max(1, tabSize)))];
    view?.dispatch({ effects: tabSlot.reconfigure(ext) });
  });
  $effect(() => {
    const ext = EditorState.readOnly.of(readOnly);
    view?.dispatch({ effects: readOnlySlot.reconfigure(ext) });
  });
  $effect(() => {
    const ext = numbersFrom(lineBase);
    view?.dispatch({ effects: numbersSlot.reconfigure(ext) });
  });
  $effect(() => {
    const ext = fontTheme(fontSize, rowHeight);
    view?.dispatch({ effects: fontSlot.reconfigure(ext) });
  });
  $effect(() => {
    const ext = hints ?? [];
    view?.dispatch({ effects: hintsSlot.reconfigure(ext) });
  });
  $effect(() => {
    const ext = invisibles ?? [];
    view?.dispatch({ effects: invisSlot.reconfigure(ext) });
  });
  // Turning folding off also unfolds what was folded (the fold state goes with it).
  $effect(() => {
    const ext = codeFolding ? folding() : [];
    view?.dispatch({ effects: foldSlot.reconfigure(ext) });
  });

  // Decorations; bring the current find hit into view when it moves.
  let lastCurrent = -1;
  let lastMatcher: DecoConfig['matcher'] = null;
  $effect(() => {
    const cfg = deco;
    if (!view) return;
    untrack(() => {
      view!.dispatch({ effects: setDecoConfig.of(cfg) });
      if (cfg.current >= 0 && (cfg.current !== lastCurrent || cfg.matcher !== lastMatcher)) {
        const hit = view!.state.field(findHits)[cfg.current];
        if (hit) view!.dispatch({ effects: EditorView.scrollIntoView(hit.from, { y: 'center' }) });
      }
      lastCurrent = cfg.current;
      lastMatcher = cfg.matcher;
    });
  });

  /** The selected text if it's on one line, else the word at the cursor. */
  function wordUnderCursor(state: EditorState): Word | null {
    const sel = state.selection.main;
    if (!sel.empty) {
      const text = state.sliceDoc(sel.from, sel.to);
      return text.includes('\n') ? null : wordInfo(state, sel.from, sel.to);
    }
    const w = state.wordAt(sel.head);
    return w && !w.empty ? wordInfo(state, w.from, w.to) : null;
  }

  // ── For the panel around it ────────────────────────────────────────────────

  /** The selection on one line, or the word at the cursor. */
  export function wordAtCursor(): Word | null {
    return view ? wordUnderCursor(view.state) : null;
  }

  /** The cursor: line from 1, column in UTF-16 units. */
  export function cursor(): { line: number; col: number } | null {
    if (!view) return null;
    const head = view.state.selection.main.head;
    const line = view.state.doc.lineAt(head);
    return { line: line.number, col: head - line.from };
  }

  /** Go to a line (from 1) and column, selecting `len` characters from there. */
  export function revealAt(line: number, col = 0, len = 0): void {
    if (!view) return;
    const l = view.state.doc.line(Math.min(Math.max(1, line), view.state.doc.lines));
    const from = Math.min(l.from + Math.max(0, col), l.to);
    const to = Math.min(from + Math.max(0, len), l.to);
    view.dispatch({ selection: { anchor: from, head: to }, effects: EditorView.scrollIntoView(from, { y: 'center' }) });
    view.focus();
  }

  export function lineCount(): number {
    return view?.state.doc.lines ?? 0;
  }

  /** Move to the bracket matching the one at the cursor. */
  export function matchingBracket(): void {
    if (view) cursorMatchingBracket(view);
  }

  /** The selected text (of the main selection), for pinning a highlight. */
  export function selectedText(): string {
    if (!view) return '';
    const { from, to } = view.state.selection.main;
    return view.state.sliceDoc(from, to).trim();
  }

  /** Scroll to the end of the document (a followed log, OCU-32). */
  export function scrollToEnd(): void {
    if (!view) return;
    view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.length, { y: 'end' }) });
  }

  /** Scroll a 0-based line to the middle of the view. */
  export function scrollToLine(line: number): void {
    if (!view) return;
    const n = Math.min(Math.max(1, line + 1), view.state.doc.lines);
    view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.line(n).from, { y: 'center' }) });
  }

  export function focus(): void {
    view?.focus();
  }

  /** What the right-click Copy and Cut take (OCU-54): the selection now, or null. */
  export function clipSelection(): Clip | null {
    return view ? clipOf(view.state) : null;
  }

  /** Cut's second half: delete what `clipSelection` read, unless it has changed since. */
  export function deleteClip(clip: Clip): boolean {
    if (!view || view.state.readOnly || !clipStillThere(view.state, clip)) return false;
    view.dispatch({ changes: clip.ranges, userEvent: 'delete.cut', scrollIntoView: true });
    view.focus();
    return true;
  }

  export function selectAll(): void {
    if (!view) return;
    view.dispatch({ selection: { anchor: 0, head: view.state.doc.length }, userEvent: 'select' });
    view.focus();
  }

  // ── For the toolbox ────────────────────────────────────────────────────────

  export function selection(): ToolSelection | null {
    if (!view) return null;
    const st = view.state;
    const sel = st.selection.main;
    const line = st.doc.lineAt(sel.head);
    const first = st.doc.lineAt(sel.from);
    // A selection ending at the start of a line doesn't take that line.
    const lastPos = sel.to > sel.from && st.doc.lineAt(sel.to).from === sel.to ? sel.to - 1 : sel.to;
    const last = st.doc.lineAt(lastPos);
    return {
      text: st.sliceDoc(sel.from, sel.to), from: sel.from, to: sel.to, head: sel.head,
      line: { text: line.text, from: line.from, to: line.to, number: line.number },
      lines: { from: first.from, to: last.to },
    };
  }

  export function docText(): string {
    return view?.state.doc.toString() ?? '';
  }

  export function sliceText(from: number, to: number): string {
    return view?.state.sliceDoc(from, to) ?? '';
  }

  export function lineAtPos(pos: number): { text: string; from: number; number: number } | null {
    if (!view) return null;
    const l = view.state.doc.lineAt(Math.min(Math.max(0, pos), view.state.doc.length));
    return { text: l.text, from: l.from, number: l.number };
  }

  /** Where a position is on screen (client coordinates), if it is in view. */
  export function coordsAt(pos: number): { left: number; top: number; bottom: number } | null {
    const c = view?.coordsAtPos(pos);
    return c ? { left: c.left, top: c.top, bottom: c.bottom } : null;
  }

  /**
   * Make several changes as one transaction (one undo step). With one change,
   * its new text ends up selected so the result is plain to see.
   */
  export function applyEdits(edits: { from: number; to: number; insert: string }[]): boolean {
    if (!view || view.state.readOnly || !edits.length) return false;
    const set = view.state.changes(edits);
    const one = edits.length === 1 ? edits[0] : null;
    view.dispatch({
      changes: set,
      userEvent: 'input.toolbox',
      ...(one ? { selection: { anchor: set.mapPos(one.from, -1), head: set.mapPos(one.to, 1) } } : {}),
      scrollIntoView: true,
    });
    view.focus();
    return true;
  }

  export function undo(): void {
    if (view) cmUndo(view);
  }

  /** Put text in place of the selection (or at the cursor), the cursor after it. */
  export function insertText(text: string): boolean {
    if (!view || view.state.readOnly) return false;
    const { from, to } = view.state.selection.main;
    view.dispatch({
      changes: { from, to, insert: text },
      selection: { anchor: from + text.length },
      userEvent: 'input.toolbox',
      scrollIntoView: true,
    });
    view.focus();
    return true;
  }

  /**
   * Insert a component (Add Markdown / Mermaid / PlantUML, OCU-27): a snippet whose first field is
   * selected, Tab moving to the next. Over the selection (`replaceSelection`, a template built
   * around it) or after it. A block goes on lines of its own, with a blank line around it in
   * Markdown (`blankLines`). One undo step.
   */
  export function insertSnippet(
    template: string,
    { block = false, blankLines = false, replaceSelection = false } = {},
  ): boolean {
    if (!view || view.state.readOnly) return false;
    const { state } = view;
    const sel = state.selection.main;
    let from = replaceSelection ? sel.from : sel.to;
    let to = sel.to;
    let text = template;
    if (block) {
      const p = blockPlacement(
        {
          before: state.sliceDoc(state.doc.lineAt(from).from, from),
          after: state.sliceDoc(to, state.doc.lineAt(to).to),
          lineAbove: state.doc.lineAt(from).number > 1 ? state.doc.line(state.doc.lineAt(from).number - 1).text : null,
          lineBelow: state.doc.lineAt(to).number < state.doc.lines ? state.doc.line(state.doc.lineAt(to).number + 1).text : null,
        },
        blankLines,
      );
      if (p.startOfLine) from = state.doc.lineAt(from).from;
      if (p.endOfLine) to = state.doc.lineAt(to).to;
      text = p.prefix + template + p.suffix;
    }
    snippet(text)(view, null, from, to);
    view.focus();
    return true;
  }

  // ── Find and replace ───────────────────────────────────────────────────────

  /**
   * Find in selection: on, limit find to the selected text (false when nothing
   * is selected); off, search the whole document again.
   */
  export function setFindInSelection(on: boolean): boolean {
    if (!view) return false;
    if (!on) {
      if (view.state.field(findScope)) view.dispatch({ effects: setFindScope.of(null) });
      return true;
    }
    const ranges = view.state.selection.ranges.filter((r) => !r.empty).map((r) => ({ from: r.from, to: r.to }));
    if (!ranges.length) return false;
    // The hits inside it show without the selection drawn over them.
    view.dispatch({ effects: setFindScope.of(ranges), selection: { anchor: view.state.selection.main.head } });
    return true;
  }

  /**
   * Replace find hits — the one at `which`, or all of them — with what `make`
   * returns for each (it gets the whole text, the hit, and the hit's number
   * from 1 among those replaced). One transaction: one undo step.
   * Returns how many were replaced and the index of the hit to make current
   * next (the first after the last replacement, wrapping to 0).
   */
  export function replaceHits(
    which: number | 'all',
    make: (doc: string, hit: Hit, n: number) => string,
  ): { count: number; next: number } {
    if (!view || view.state.readOnly) return { count: 0, next: 0 };
    const hits = view.state.field(findHits);
    const chosen = which === 'all' ? hits : hits[which] ? [hits[which]] : [];
    if (!chosen.length) return { count: 0, next: 0 };
    const doc = view.state.doc.toString();
    const changes = chosen.map((h, i) => ({ from: h.from, to: h.to, insert: make(doc, h, i + 1) }));
    const set = view.state.changes(changes);
    const last = chosen[chosen.length - 1];
    view.dispatch({
      changes: set,
      userEvent: 'input.replace',
      ...(which === 'all' ? {} : { effects: EditorView.scrollIntoView(set.mapPos(last.from, 1), { y: 'center' }) }),
    });
    const after = set.mapPos(last.to, 1);
    const next = view.state.field(findHits).findIndex((h) => h.from >= after);
    return { count: chosen.length, next: next < 0 ? 0 : next };
  }

  /** Put a cursor on every find hit (selecting it), the current one as the main one. Returns how many. */
  export function selectHits(current: number): number {
    if (!view) return 0;
    const hits = view.state.field(findHits);
    if (!hits.length) return 0;
    const main = Math.min(Math.max(0, current), hits.length - 1);
    view.dispatch({
      selection: EditorSelection.create(hits.map((h) => EditorSelection.range(h.from, h.to)), main),
      effects: EditorView.scrollIntoView(hits[main].from, { y: 'center' }),
    });
    view.focus();
    return hits.length;
  }

  /**
   * Go to a 0-based line, selecting the first find hit on it if there is one.
   * Returns that hit's index among all hits, or -1.
   */
  export function revealLine(line: number): number {
    if (!view) return -1;
    const l = view.state.doc.line(Math.min(Math.max(1, line + 1), view.state.doc.lines));
    const hits = view.state.field(findHits);
    let idx = hits.findIndex((h) => h.from >= l.from);
    if (idx >= 0 && hits[idx].from > l.to) idx = -1;
    const sel = idx >= 0 ? { anchor: hits[idx].from, head: hits[idx].to } : { anchor: l.from };
    view.dispatch({ selection: sel, effects: EditorView.scrollIntoView(l.from, { y: 'center' }) });
    view.focus();
    return idx;
  }
</script>

<div class="code-editor" bind:this={host}></div>

<style>
  .code-editor {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    background: rgba(0, 0, 0, 0.25);
  }
  :global(:root[data-theme="light"]) .code-editor { background: rgba(0, 0, 0, 0.03); }
  /* On a scheme background (lib/notesTheme) the editor shows that colour as
     it is: no tint over it, and behind the line numbers the same colour. */
  :global(:root[data-notes-bg="scheme"]) .code-editor { background: transparent; }

  /* The notes content's colours and code font (lib/notesTheme); the fallbacks
     are the interface's, for the first frame. */
  .code-editor :global(.cm-editor) {
    flex: 1;
    min-width: 0;
    height: 100%;
    color: var(--content-fg, var(--text-primary));
    background: transparent;
  }
  .code-editor :global(.cm-editor.cm-focused) { outline: none; }
  .code-editor :global(.cm-scroller) { font-family: var(--content-code-font, var(--font-mono)); }
  .code-editor :global(.cm-content) { padding: 0; caret-color: var(--content-cursor, var(--text-primary)); }
  .code-editor :global(.cm-line) { padding: 0 16px 0 4px; }
  .code-editor :global(.cm-cursor),
  .code-editor :global(.cm-dropCursor) { border-left-color: var(--content-cursor, var(--text-primary)); }

  .code-editor :global(.cm-selectionBackground),
  .code-editor :global(.cm-editor.cm-focused .cm-selectionBackground),
  .code-editor :global(.cm-content ::selection) {
    background: rgba(0, 122, 255, 0.30) !important; /* fallback */
    background: var(--content-selection, color-mix(in srgb, var(--accent, #007aff) 30%, transparent)) !important;
  }

  /* The line-number gutter stays put and dims the text scrolled under it
     (--line-numbers-bg, app.css), with a thin line at its side. It hides the page under it, so it
     takes the page's label colour itself (--page-tint, MainPanel). */
  .code-editor :global(.cm-gutters) {
    background: var(--page-tint, none), var(--line-numbers-bg);
    border-right: none;
    box-shadow: 1px 0 0 var(--border-divider);
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
  }
  :global(:root[data-notes-bg="scheme"]) .code-editor :global(.cm-gutters) {
    background: var(--page-tint, none), var(--content-line-numbers);
  }
  .code-editor :global(.cm-lineNumbers .cm-gutterElement) {
    min-width: 20px;
    padding: 0 10px 0 14px;
    text-align: right;
  }

  /* Folding: a kind glyph per block, ▾ under the pointer, ▸ when folded. */
  .code-editor :global(.cm-foldGutter .cm-gutterElement) {
    padding: 0 4px 0 0;
    cursor: pointer;
  }
  .code-editor :global(.cm-fold-marker) {
    display: inline-block;
    width: 12px;
    text-align: center;
    font: 600 10px/1 var(--font-mono);
    opacity: 0.75;
  }
  .code-editor :global(.cm-fold-function) { color: var(--hl-title); }
  .code-editor :global(.cm-fold-class)    { color: var(--hl-type); }
  .code-editor :global(.cm-fold-loop)     { color: var(--hl-keyword); }
  .code-editor :global(.cm-fold-block),
  .code-editor :global(.cm-folded)        { color: var(--text-secondary); }
  .code-editor :global(.cm-fold-chevron) { display: none; }
  .code-editor :global(.cm-fold-marker:hover) { opacity: 1; }
  .code-editor :global(.cm-fold-marker:hover .cm-fold-icon) { display: none; }
  .code-editor :global(.cm-fold-marker:hover .cm-fold-chevron) { display: inline; }
  /* Plain blocks: only while the gutter is hovered. */
  .code-editor :global(.cm-gutters:hover .cm-fold-block .cm-fold-chevron) { display: inline; }
  /* A folded line: a faint tint across the row. */
  .code-editor :global(.cm-foldedLine) {
    background: rgba(0, 122, 255, 0.10); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 12%, transparent);
  }
  .code-editor :global(.cm-foldPlaceholder) {
    margin: 0 4px;
    padding: 0 5px;
    border: 1px solid var(--border-subtle);
    border-radius: 3px;
    background: var(--bg-item-hover);
    color: var(--text-secondary);
    font-size: 0.85em;
    cursor: pointer;
  }

  /* The faint box around a block selection. */
  .code-editor :global(.cm-blockOutline) {
    border: 1px solid rgba(0, 122, 255, 0.45); /* fallback */
    border: 1px solid color-mix(in srgb, var(--accent, #007aff) 55%, transparent);
    border-radius: 2px;
    box-sizing: border-box;
  }

  /* Find in selection: the text being searched. */
  .code-editor :global(.cm-find-scope) {
    background: rgba(0, 122, 255, 0.08); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 10%, transparent);
  }

  /* The other places the word at the cursor appears: a soft tint, not a find hit. */
  .code-editor :global(.cm-selectionMatch) {
    background: rgba(0, 122, 255, 0.14); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 16%, transparent);
    border-radius: 2px;
  }
  .code-editor :global(.cm-selectionMatch-main) { background: transparent; }

  /* The bracket matching the one at the cursor. */
  .code-editor :global(.cm-matchingBracket) {
    background: transparent;
    outline: 1px solid color-mix(in srgb, var(--text-secondary) 70%, transparent);
    border-radius: 1px;
  }
  .code-editor :global(.cm-nonmatchingBracket) { background: rgba(255, 59, 48, 0.25); }

  /* Paths in traces, while ⌘ is held. */
  .code-editor :global(.cm-cmdHeld .cm-traceLink) {
    text-decoration: underline;
    text-decoration-color: var(--accent, #007aff);
    text-underline-offset: 2px;
    cursor: pointer;
  }

  /* ⌘ over a name: it links to its definition. */
  .code-editor :global(.cm-defLink) {
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  /* User colour rules win over syntax colours, however the marks nest. */
  .code-editor :global(.cm-rule),
  .code-editor :global(.cm-rule *) { color: var(--rule-color) !important; }

  /* Lines with find hits, the current one, a JSON error. */
  .code-editor :global(.cm-match-line)    { background: rgba(255, 204, 0, 0.08); }
  .code-editor :global(.cm-current-match) { background: rgba(255, 204, 0, 0.22); }
  .code-editor :global(.cm-json-error)    { background: rgba(255, 59, 48, 0.20); box-shadow: inset 3px 0 0 #ff3b30; }
  :global(:root[data-theme="light"]) .code-editor :global(.cm-match-line)    { background: rgba(255, 204, 0, 0.15); }
  :global(:root[data-theme="light"]) .code-editor :global(.cm-current-match) { background: rgba(255, 204, 0, 0.40); }
</style>
