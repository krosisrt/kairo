<script lang="ts">
  import { keysOf, label as keyLabel } from '$lib/shortcuts';
  import { X } from '$lib/icons';
  /**
   * The toolbox in one editor panel: Inspect (a popover on the value at the
   * cursor), Transform (replace the selection, one undo step), Convert (a new
   * untitled tab beside this one) and Generate (insert at the cursor). The
   * panel calls in through the exported functions; menus and the Tools
   * palette list the same tools.
   */
  import { writeText } from '@tauri-apps/plugin-clipboard-manager';
  import type CodeEditor from '../CodeEditor.svelte';
  import { omnibox } from '$lib/omnibox.svelte';
  import type { ToolEntry } from '$lib/codeNav.svelte';
  import ToolPopover from './ToolPopover.svelte';
  import ToolCard from './ToolCard.svelte';
  import GeneratorPanel from './GeneratorPanel.svelte';
  import QueryPanel from './QueryPanel.svelte';
  import type { MenuEntry } from '$lib/contextMenu';
  import { documents, isUntitled } from '$lib/documents.svelte';
  import { layout } from '$lib/layout.svelte';
  import { toolHost, type GeneratorTab } from '$lib/toolbox.svelte';
  import type { Card, CardAction, Ctx, NewDoc, Tool } from '$lib/tools/types';
  import { inspectAt, inspectSelection, inspectorById } from '$lib/tools/inspectors';
  import { CONVERT_GROUPS, TRANSFORM_GROUPS, TOOLS, extract, runTool as runToolFn, toolById } from '$lib/tools/tools';
  import { editsForAll, jsonAware, positionInDoc, type Edit } from '$lib/tools/apply';
  import { now, uuidV4, uuidV7 } from '$lib/tools/generate';
  import { openRegexChecker as openCheckerTab } from '$lib/regexcheck/store.svelte';
  import type { FlavourId } from '$lib/regexcheck/flavours';

  type Editor = ReturnType<typeof CodeEditor>;

  interface Props {
    editor: () => Editor | undefined;
    /** The document's path (null for none; `untitled:` for an untitled one). */
    path: string | null;
    fileName: string;
    lang: string | null;
    readOnly: boolean;
    tabSize: number;
    pinnedTools: string[];
    valueHints: 'off' | 'logs' | 'everywhere';
    showInvisibles: boolean;
    /** The Regex Checker's last flavours. */
    regexFlavours?: string[];
    onFlash: (message: string) => void;
    /** A tool's verdict on the text (Validate JSON): where it fails, in the document, from 1. */
    onCheck?: (result: { ok: boolean; message: string; line?: number; col?: number; whole: boolean }) => void;
  }

  let { editor, path, fileName, lang, readOnly, tabSize, pinnedTools, valueHints, showInvisibles, regexFlavours = [], onFlash, onCheck }: Props = $props();

  export function ctx(): Ctx {
    let tz = 'UTC';
    try {
      tz = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
    } catch {
      // UTC
    }
    return { fileName, lang, readOnly, now: Date.now(), tz, tabSize };
  }

  // ── State ──────────────────────────────────────────────────────────────────

  type Anchor = { left: number; top: number; bottom: number };
  interface Entry {
    card: Card;
    /** Where the value is in the document, when the card is about one. */
    range: { from: number; to: number } | null;
  }
  type Pop =
    | { kind: 'card'; anchor: Anchor; entries: Entry[]; index: number }
    | { kind: 'generator'; anchor: Anchor; tab?: GeneratorTab }
    | { kind: 'query'; anchor: Anchor; mode: 'jsonpath' | 'regex'; source: string; sourceLabel: string; offset: number };

  let pop = $state<Pop | null>(null);
  interface ToastAction { label: string; run: () => void }
  let toast = $state<{ message: string; actions: ToastAction[] } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  // Another document: whatever was open was about the previous one.
  $effect(() => {
    void path;
    pop = null;
    toast = null;
  });

  function showToast(message: string, actions: ToastAction[] = [], ms = 6000) {
    toast = { message, actions };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), ms);
  }

  const short = (s: string, n = 40) => {
    const one = s.replace(/\s+/g, ' ');
    return one.length > n ? one.slice(0, n - 1) + '…' : one;
  };

  async function copy(text: string, what: string) {
    try {
      await writeText(text);
      onFlash(`Copied ${what}`);
    } catch (e) {
      onFlash(`Couldn't copy: ${e}`);
    }
  }

  function anchorAt(pos: number): Anchor {
    const c = editor()?.coordsAt(pos);
    if (c) return c;
    return { left: window.innerWidth / 2 - 180, top: 80, bottom: 80 };
  }

  const dirOf = (p: string | null) => (p && !isUntitled(p) && p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : null);

  function openDoc(d: NewDoc) {
    const p = documents.createUntitled(d.name, d.text, { note: d.note, dir: dirOf(path) });
    layout.openBeside(p);
  }

  // ── What a tool works on ───────────────────────────────────────────────────

  interface Target {
    from: number;
    to: number;
    text: string;
    /** A single value (JSON-aware replacement applies). */
    value: boolean;
    /** The whole document, because nothing was selected. */
    whole: boolean;
    /** The inspector that recognised the value (for Do All). */
    inspectorId?: string;
  }

  /** The value under the cursor, as the inspectors see it (document offsets), best first. */
  function valuesAtCursor() {
    const s = editor()?.selection();
    if (!s) return [];
    return inspectAt(s.line.text, s.head - s.line.from, ctx())
      .map((f) => ({ ...f, from: f.from + s.line.from, to: f.to + s.line.from }));
  }

  /** The selection's value without outer spaces and one pair of quotes, in document offsets. */
  function selectionValue(): { from: number; to: number; text: string } | null {
    const s = editor()?.selection();
    if (!s || !s.text) return null;
    let from = s.from + (s.text.length - s.text.trimStart().length);
    let t = s.text.trim();
    const q = /^(["'`])([\s\S]*)\1$/.exec(t);
    if (q) {
      from += 1;
      t = q[2];
    }
    return { from, to: from + t.length, text: t };
  }

  function targetFor(tool: Tool): Target | null {
    const ed = editor();
    const s = ed?.selection();
    if (!ed || !s) return null;
    const c = ctx();
    if (s.text) {
      if (tool.lines) {
        return { from: s.lines.from, to: s.lines.to, text: ed.sliceText(s.lines.from, s.lines.to), value: false, whole: false };
      }
      const single = !s.text.includes('\n');
      const id = single ? inspectSelection(s.text, c)[0]?.id : undefined;
      return { from: s.from, to: s.to, text: s.text, value: single, whole: false, inspectorId: id };
    }
    if (tool.wholeDoc) {
      const text = ed.docText();
      return { from: 0, to: text.length, text, value: false, whole: true };
    }
    for (const f of valuesAtCursor()) {
      let ok = false;
      try {
        ok = tool.applies(f.text, c);
      } catch {
        ok = false;
      }
      if (ok) return { from: f.from, to: f.to, text: f.text, value: true, whole: false, inspectorId: f.card.id };
    }
    const w = ed.wordAtCursor();
    if (w) return { from: w.from, to: w.to, text: w.text, value: true, whole: false };
    return null;
  }

  /** The text a tool would get, for deciding whether it applies (menus, palette). */
  function inputFor(tool: Tool, sel: string, lines: string, doc: () => string, value: string): string {
    if (sel) return tool.lines ? lines : sel;
    return tool.wholeDoc ? doc() : value;
  }

  // ── Inspect ────────────────────────────────────────────────────────────────

  /** The Inspect popover for the selection, or for the value at `pos` (the cursor by default). */
  export function inspect(pos?: number): void {
    const ed = editor();
    const s = ed?.selection();
    if (!ed || !s) return;
    const c = ctx();
    let entries: Entry[] = [];
    if (pos === undefined && s.text) {
      const v = selectionValue();
      if (v) entries = inspectSelection(s.text, c).map((card) => ({ card, range: { from: v.from, to: v.to } }));
    } else {
      const at = pos ?? s.head;
      const line = ed.lineAtPos(at);
      if (line) {
        entries = inspectAt(line.text, at - line.from, c)
          .map((f) => ({ card: f.card, range: { from: line.from + f.from, to: line.from + f.to } }));
      }
    }
    if (!entries.length) {
      onFlash(s.text && pos === undefined
        ? 'Not a value the toolbox knows: try a date, epoch, JWT, Base64, URL, UUID, IP, colour or number'
        : 'Nothing to inspect here: put the cursor on a date, epoch, JWT, Base64, URL, UUID, IP, colour or number');
      return;
    }
    pop = { kind: 'card', anchor: anchorAt(entries[0].range?.from ?? s.head), entries, index: 0 };
  }

  async function onCardAction(entry: Entry, a: CardAction) {
    const ed = editor();
    if (!ed) return;
    if (readOnly || !entry.range) {
      void copy(a.text, short(a.text));
      return;
    }
    const edit = jsonAware(ed.docText(), { from: entry.range.from, to: entry.range.to, insert: a.text }, ctx());
    ed.applyEdits([edit]);
    pop = null;
    await afterReplace(`Replaced with ${short(a.text)}`, a.toolId, entry.card.id);
  }

  /** The toast after a replacement: Undo, and Do All when other values could change the same way. */
  async function afterReplace(message: string, toolId?: string, inspectorId?: string) {
    const ed = editor();
    if (!ed) return;
    const undo: ToastAction = { label: `Undo ${keyLabel('undo')}`, run: () => { ed.undo(); toast = null; } };
    showToast(message, [undo]);
    if (!toolId || !inspectorId) return;
    const tool = toolById(toolId);
    const ins = inspectorById(inspectorId);
    const doc = ed.docText();
    if (!tool || !ins || doc.length > 5_000_000) return;
    const edits = await editsForAll(doc, ins, tool, ctx());
    if (!edits.length || toast?.message !== message) return;
    showToast(message, [undo, {
      label: `Do All ${edits.length}`,
      run: async () => {
        // Worked out again on the text as it is now.
        const fresh = await editsForAll(ed.docText(), ins, tool, ctx());
        if (fresh.length && ed.applyEdits(fresh)) {
          showToast(`Replaced ${fresh.length} more ${fresh.length === 1 ? 'value' : 'values'}`, [{ label: `Undo ${keyLabel('undo')}`, run: () => { ed.undo(); toast = null; } }]);
        }
      },
    }], 10000);
  }

  // ── Transform / Convert ────────────────────────────────────────────────────

  export async function runTool(tool: Tool): Promise<void> {
    const ed = editor();
    if (!ed) return;
    pop = null;
    const c = ctx();
    const target = targetFor(tool);
    if (!target) {
      onFlash(`${tool.title}: select some text first`);
      return;
    }
    let out;
    if (tool.id.startsWith('extract.')) {
      const ins = inspectorById(tool.id.slice('extract.'.length))!;
      out = extract(ins, target.text, c, { path: target.whole && path && !isUntitled(path) ? path : null });
    } else {
      out = await runToolFn(tool, target.text, c);
    }
    switch (out.type) {
      case 'error':
        onFlash(out.message);
        return;
      case 'check': {
        const at = out.at ? positionInDoc(ed.docText(), target.from, out.at) : undefined;
        if (onCheck) onCheck({ ok: out.ok, message: out.message, line: at?.line, col: at?.col, whole: target.whole });
        else onFlash(at ? `Line ${at.line}:${at.col}: ${out.message}` : out.message);
        return;
      }
      case 'card':
        pop = { kind: 'card', anchor: anchorAt(target.from), entries: [{ card: out.card, range: null }], index: 0 };
        return;
      case 'doc':
        openDoc(out.doc);
        return;
      case 'text': {
        if (out.text === target.text) {
          onFlash(`${tool.title}: no change`);
          return;
        }
        if (readOnly) {
          await copy(out.text, `the result (${tool.title}): this document is read-only`);
          return;
        }
        let edit: Edit = { from: target.from, to: target.to, insert: out.text };
        if (target.value) edit = jsonAware(ed.docText(), edit, c);
        ed.applyEdits([edit]);
        await afterReplace(
          target.whole ? `${tool.title} · whole document` : `${tool.title}: ${short(target.text, 24)} → ${short(out.text, 24)}`,
          target.value ? tool.id : undefined,
          target.inspectorId,
        );
      }
    }
  }

  export function runToolById(id: string): void {
    const t = toolById(id);
    if (t) void runTool(t);
  }

  // ── Generate ───────────────────────────────────────────────────────────────

  export function openGenerator(tab?: GeneratorTab): void {
    const s = editor()?.selection();
    if (!s) return;
    pop = { kind: 'generator', anchor: anchorAt(s.head), tab };
  }

  function insert(text: string, what: string) {
    const ed = editor();
    if (!ed) return;
    if (readOnly) {
      void copy(text, `${what}: this document is read-only`);
      return;
    }
    ed.insertText(text);
    pop = null;
  }

  export function insertQuick(kind: 'uuid4' | 'uuid7' | 'nowIso' | 'nowEpoch'): void {
    const c = ctx();
    const text = kind === 'uuid4' ? uuidV4() : kind === 'uuid7' ? uuidV7() : now(kind === 'nowIso' ? 'isoUtc' : 'epoch', Date.now(), c.tz);
    insert(text, short(text));
  }

  // ── Query (JSON path, regex) and Compare ───────────────────────────────────

  export function openQuery(mode: 'jsonpath' | 'regex'): void {
    const ed = editor();
    const s = ed?.selection();
    if (!ed || !s) return;
    const useSel = !!s.text && s.text.length > 1;
    pop = {
      kind: 'query',
      anchor: anchorAt(useSel ? s.from : s.head),
      mode,
      source: useSel ? s.text : ed.docText(),
      sourceLabel: useSel ? 'the selection' : fileName || 'this document',
      offset: useSel ? s.from : 0,
    };
  }

  function jumpTo(offsetBase: number, line: number, col: number, len: number) {
    const ed = editor();
    if (!ed) return;
    if (offsetBase === 0) {
      ed.revealAt(line, col, len);
      return;
    }
    // Lines counted inside the selection: from where it starts.
    const first = ed.lineAtPos(offsetBase);
    if (!first) return;
    const startCol = line === 1 ? offsetBase - first.from : 0;
    ed.revealAt(first.number + line - 1, startCol + col, len);
  }

  export function compareSelection(): void {
    const ed = editor();
    const s = ed?.selection();
    if (!ed || !s) return;
    const text = s.text || ed.docText();
    const label = s.text ? `${fileName}:${s.line.number}` : fileName || 'document';
    const kept = toolHost.kept;
    if (!kept) {
      toolHost.kept = { label, text };
      onFlash('Kept for Compare: now select the other text and choose Compare with Kept Selection');
      return;
    }
    toolHost.kept = null;
    toolHost.compare?.({ kind: 'text', label: kept.label, text: kept.text }, { kind: 'text', label, text });
  }

  // ── Regex Checker ──────────────────────────────────────────────────────────

  /** A Regex Checker beside this document: the selected pattern, tested on this document. */
  export function openRegexChecker(pattern?: string): void {
    const s = editor()?.selection();
    const sel = pattern ?? (s?.text && !s.text.includes('\n') ? s.text : '');
    pop = null;
    openCheckerTab({ pattern: sel, sourcePath: path, flavours: regexFlavours as FlavourId[] });
  }

  // ── Invisible characters ───────────────────────────────────────────────────

  export function toggleInvisibles(): void {
    toolHost.updateSettings?.({ showInvisibles: !showInvisibles });
    onFlash(showInvisibles ? 'Invisible characters hidden' : 'Showing spaces, tabs, line endings (↵ LF, ␍␊ CRLF) and hidden characters');
  }

  // ── Menus and the palette ──────────────────────────────────────────────────

  function destination(tool: Tool, hasSel: boolean): string {
    if (tool.destination) return tool.destination;
    if (tool.kind === 'inspect') return 'popover';
    if (tool.kind === 'convert') return 'new tab';
    if (readOnly) return 'copies result';
    if (hasSel) return 'replaces selection';
    return tool.wholeDoc ? 'replaces document' : 'replaces value';
  }

  interface Listed { tool: Tool; enabled: boolean; detected: boolean }

  function listAll(): { listed: Listed[]; hasSel: boolean; hasValue: boolean } {
    const ed = editor();
    const s = ed?.selection();
    const c = ctx();
    const sel = s?.text ?? '';
    const lines = s && sel ? ed!.sliceText(s.lines.from, s.lines.to) : '';
    let docCache: string | null = null;
    const doc = () => (docCache ??= ed?.docText() ?? '');
    const values = sel ? [] : valuesAtCursor();
    const value = values[0]?.text ?? (sel ? '' : ed?.wordAtCursor()?.text ?? '');
    const listed = TOOLS.map((tool) => {
      // The value under the cursor: whichever reading the tool can use.
      let input = inputFor(tool, sel, lines, doc, value);
      if (!sel && !tool.wholeDoc) {
        const fit = values.find((f) => { try { return tool.applies(f.text, c); } catch { return false; } });
        if (fit) input = fit.text;
      }
      let enabled = false, detected = false;
      try {
        enabled = input.length > 0 && tool.applies(input, c);
        detected = enabled && !!tool.detects?.(input, c);
      } catch {
        // not applicable
      }
      return { tool, enabled, detected };
    });
    return { listed, hasSel: !!sel, hasValue: !!sel || values.length > 0 };
  }

  export function contextEntries(): MenuEntry[] {
    const { listed, hasSel, hasValue } = listAll();
    const entry = (l: Listed, label = l.tool.title): MenuEntry => ({ label, enabled: l.enabled, action: () => void runTool(l.tool) });
    const detectedT = listed.filter((l) => l.detected && TRANSFORM_GROUPS.includes(l.tool.group));
    const detectedC = listed.filter((l) => l.detected && CONVERT_GROUPS.includes(l.tool.group));
    const group = (g: string): MenuEntry => ({ label: g, submenu: listed.filter((l) => l.tool.group === g).map((l) => entry(l)) });
    const pinned = pinnedTools.map((id) => listed.find((l) => l.tool.id === id)).filter((l): l is Listed => !!l);
    const gen = readOnly ? 'Generate and Copy' : 'Generate at Cursor';
    const hint = (mode: typeof valueHints, label: string): MenuEntry => ({
      label: `${valueHints === mode ? '✓ ' : '    '}${label}`,
      action: () => toolHost.updateSettings?.({ valueHints: mode }),
    });
    return [
      { label: 'Inspect', accelerator: keysOf('inspect'), enabled: hasValue, action: () => inspect() },
      {
        label: readOnly ? 'Transform and Copy' : 'Transform',
        submenu: [
          ...pinned.filter((l) => TRANSFORM_GROUPS.includes(l.tool.group)).map((l) => entry(l)),
          ...detectedT.filter((l) => !pinnedTools.includes(l.tool.id)).map((l) => entry(l, `${l.tool.title}  ·  detected`)),
          'separator',
          ...TRANSFORM_GROUPS.map(group),
        ],
      },
      {
        label: 'Convert to New Tab',
        submenu: [
          ...detectedC.map((l) => entry(l, `${l.tool.title}  ·  detected`)),
          'separator',
          ...listed.filter((l) => l.tool.group === 'Convert' && !l.detected).map((l) => entry(l)),
          'separator',
          { label: 'Extract', submenu: listed.filter((l) => l.tool.group === 'Extract').map((l) => entry(l)) },
          'separator',
          { label: 'JSON Path…', action: () => openQuery('jsonpath') },
          { label: 'Regex Tester…', action: () => openQuery('regex') },
          { label: 'Regex Checker (all flavours)…', action: () => openRegexChecker() },
        ],
      },
      {
        label: toolHost.kept ? `Compare with Kept Selection (${short(toolHost.kept.label, 24)})` : hasSel ? 'Keep Selection for Compare' : 'Keep Document for Compare',
        action: compareSelection,
      },
      {
        label: gen,
        submenu: [
          { label: 'Password…', action: () => openGenerator('password') },
          { label: 'Passphrase…', action: () => openGenerator('passphrase') },
          { label: 'Token…', action: () => openGenerator('token') },
          'separator',
          { label: 'UUID v4', action: () => insertQuick('uuid4') },
          { label: 'UUID v7', action: () => insertQuick('uuid7') },
          { label: 'Current Time (ISO 8601)', action: () => insertQuick('nowIso') },
          { label: 'Current Time (Unix seconds)', action: () => insertQuick('nowEpoch') },
          'separator',
          { label: 'More…', action: () => openGenerator() },
        ],
      },
      {
        label: 'Value Hints',
        submenu: [hint('off', 'Off'), hint('logs', 'In Log Files'), hint('everywhere', 'Everywhere')],
      },
      { label: showInvisibles ? 'Hide Invisible Characters' : 'Show Invisible Characters', action: toggleInvisibles },
      { label: 'All Tools…', accelerator: keysOf('tools'), action: openPalette },
    ];
  }

  /** Every tool, as the search field lists them after ">" (⇧⌘P). */
  export function openPalette(): void {
    pop = null;
    omnibox.open('>');
  }

  /** The tools for the search field's command list: what each does here, now. */
  export function paletteEntries(): ToolEntry[] {
    const { listed, hasSel } = listAll();
    const entries: ToolEntry[] = [];
    const add = (item: { label: string; description: string; detail: string }, run: () => void) => {
      entries.push({ ...item, run });
    };
    const s = editor()?.selection();
    const c = ctx();
    const cards = s?.text ? inspectSelection(s.text, c) : valuesAtCursor().map((f) => f.card);
    if (cards.length) add({ label: 'Inspect', description: `${cards[0].title} · detected`, detail: 'popover' }, () => inspect());

    const rank = (l: Listed) => (pinnedTools.includes(l.tool.id) ? 0 : l.detected ? 1 : 2);
    const usable = listed.filter((l) => l.enabled).sort((a, b) => rank(a) - rank(b));
    for (const l of usable) {
      const tag = pinnedTools.includes(l.tool.id) ? ' · pinned' : l.detected ? ' · detected' : '';
      add({ label: l.tool.title, description: `${l.tool.group}${tag}`, detail: destination(l.tool, hasSel) }, () => void runTool(l.tool));
    }
    add({ label: 'JSON Path…', description: 'Convert · query the JSON', detail: 'popover' }, () => openQuery('jsonpath'));
    add({ label: 'Regex Tester…', description: 'Convert · matches and groups', detail: 'popover' }, () => openQuery('regex'));
    add({ label: 'Regex Checker…', description: 'JavaScript, Python, PCRE2, Java, .NET, macOS, Linux, PostgreSQL…', detail: 'tab beside' }, () => openRegexChecker());
    add({
      label: toolHost.kept ? 'Compare with Kept Selection' : 'Keep Selection for Compare',
      description: toolHost.kept ? `against ${toolHost.kept.label}` : 'then choose the other text',
      detail: toolHost.kept ? 'compare view' : 'remembers it',
    }, compareSelection);
    const at = readOnly ? 'copies' : 'at cursor';
    add({ label: 'Generate Password…', description: 'Generate', detail: at }, () => openGenerator('password'));
    add({ label: 'Generate Passphrase…', description: 'Generate · EFF word list', detail: at }, () => openGenerator('passphrase'));
    add({ label: 'Generate Token…', description: 'Generate · random bytes', detail: at }, () => openGenerator('token'));
    add({ label: 'Insert UUID v4', description: 'Generate · random', detail: at }, () => insertQuick('uuid4'));
    add({ label: 'Insert UUID v7', description: 'Generate · time-ordered', detail: at }, () => insertQuick('uuid7'));
    add({ label: 'Insert Current Time (ISO 8601)', description: 'Generate', detail: at }, () => insertQuick('nowIso'));
    add({ label: 'Insert Current Time (Unix seconds)', description: 'Generate', detail: at }, () => insertQuick('nowEpoch'));
    add({
      label: showInvisibles ? 'Hide Invisible Characters' : 'Show Invisible Characters',
      description: 'View · spaces, tabs, LF / CRLF, zero-width and control characters',
      detail: showInvisibles ? 'on' : 'off',
    }, toggleInvisibles);
    for (const [mode, label] of [['off', 'Off'], ['logs', 'In Log Files'], ['everywhere', 'Everywhere']] as const) {
      add({ label: `Value Hints: ${label}`, description: valueHints === mode ? 'current' : 'Settings', detail: '' },
        () => toolHost.updateSettings?.({ valueHints: mode }));
    }
    return entries;
  }
</script>

{#if pop?.kind === 'card'}
  {@const p = pop}
  {@const entry = p.entries[p.index]}
  <ToolPopover anchor={p.anchor} width={380} onClose={() => (pop = null)}>
    <ToolCard
      card={entry.card}
      others={p.entries.filter((_, i) => i !== p.index).map((e) => e.card)}
      readOnly={readOnly || !entry.range}
      onSwitch={(c) => { const i = p.entries.findIndex((e) => e.card === c); if (i >= 0) pop = { ...p, index: i }; }}
      onAction={(a) => void onCardAction(entry, a)}
      onOpenDoc={() => { if (entry.card.doc) { openDoc(entry.card.doc); pop = null; } }}
      onCopy={(text, what) => void copy(text, what)}
    />
  </ToolPopover>
{:else if pop?.kind === 'generator'}
  <ToolPopover anchor={pop.anchor} width={360} onClose={() => (pop = null)}>
    <GeneratorPanel
      initialTab={pop.tab}
      {ctx}
      {readOnly}
      onInsert={(t) => insert(t, 'the value')}
      onCopy={(t, what) => void copy(t, what)}
    />
  </ToolPopover>
{:else if pop?.kind === 'query'}
  {@const q = pop}
  <ToolPopover anchor={q.anchor} width={440} autofocus onClose={() => (pop = null)}>
    <QueryPanel
      onCheckAll={(p) => openRegexChecker(p)}
      mode={q.mode}
      source={q.source}
      sourceLabel={q.sourceLabel}
      {tabSize}
      onJump={(line, col, len) => jumpTo(q.offset, line, col, len)}
      onOpenDoc={(name, text, note) => { openDoc({ name, text, note }); pop = null; }}
    />
  </ToolPopover>
{/if}

{#if toast}
  <div class="tool-toast" role="status">
    <span class="msg">{toast.message}</span>
    {#each toast.actions as a (a.label)}
      <button class="act" onclick={() => a.run()}>{a.label}</button>
    {/each}
    <button class="close" aria-label="Dismiss" onclick={() => (toast = null)}><X size={12} /></button>
  </div>
{/if}

<style>
  .tool-toast {
    position: absolute;
    right: 16px;
    bottom: 14px;
    z-index: 26;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: calc(100% - 32px);
    padding: 7px 10px 7px 12px;
    border-radius: 8px;
    background: var(--bg-raised);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    color: var(--text-primary);
    font-size: var(--font-size-xs);
  }
  .msg { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .act, .close {
    flex-shrink: 0;
    border: none;
    background: none;
    color: var(--accent-line);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    padding: 0;
    white-space: nowrap;
  }
  .close { color: var(--text-secondary); font-weight: 400; font-size: 14px; line-height: 1; }
  .act:focus-visible, .close:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
</style>
