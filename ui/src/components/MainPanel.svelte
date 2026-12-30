<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { Search, Tag, ChevronLeft, ChevronRight, Save, SaveAll, Eye, WrapText, TabWidth, Eraser, PanelRight, ZoomOut, Braces, CircleCheck, CircleAlert, Info, Copy, Check, MoreHorizontal, ListTree, Map as MapIcon, Scan, Download, ImageDown, StretchHorizontal, Lock, Wrench, FilePlus, ArchiveRestore, Logs, Minus, Plus, X, Sun, Moon, Columns3, Sigma, Rows3 } from '$lib/icons';
  import { fadeMotion, heightMotion } from '@krosis/theme-kit/svelte';
  import Minimap from './Minimap.svelte';
  import Sealed from '$lib/sealed/Sealed.svelte';
  import { pagePoint } from '$lib/sealed/frame';
  import { FAR_FROM, prepareFar } from '$lib/markdown/prepare';
  import { Kept, byPiece, inSlices } from '$lib/markdown/slices';
  import '$lib/sealed/document.css';
  import CodeEditor, { type Word } from './CodeEditor.svelte';
  import QuickPick, { type PickItem } from './QuickPick.svelte';
  import type { DecoConfig, Hit } from '$lib/editor/decorations';
  import Outline from './Outline.svelte';
  import TableView from './TableView.svelte';
  import WorkbookView from './WorkbookView.svelte';
  import { delimiterOf } from '$lib/table/csv';
  import { editsInPreview, isJsonLines, isWorkbook, previewKind } from '$lib/preview';
  import { historyOf } from '$lib/table/edit';
  import DiagramMap from './DiagramMap.svelte';
  import { splitPlantUmlPages } from '$lib/plantumlPages';
  import { drawDiagram } from '$lib/drawing';
  import { diagramPng } from '$lib/diagramPng';
  import { renderDiagramBlock, injectDiagramSvgs, blockCards, type DiagramBlock } from '$lib/mdDiagrams';
  import { DEFAULT_DIAGRAM_LOOKS, cardStyle, lookFor, ownAppearance, type DiagramLooks } from '$lib/diagramLooks';
  import {
    DIAGRAM_CARD, diagramChoiceFor, hasDiagramOverride, notesAppearance, resolveDiagramTheme, setDiagramChoice,
    type DiagramChoice,
  } from '$lib/diagramTheme.svelte';
  import { hasTabWidth, setTabWidth, tabWidthFor } from '$lib/tabWidth.svelte';
  import { isMarpDocument } from '$lib/marpDetect';
  import {
    MARKDOWN, MERMAID, PLANTUML, fenced, imageTemplate, plainText, type Component, type ComponentKind,
  } from '$lib/components/catalog';
  import { openSettingsWindow, pickImage } from '$lib/tauri';
  import { localImages, localImageRefs, rewriteLocalImages } from '$lib/localImages.svelte';
  import { validateJson, isMinifiedJson, type JsonError } from '$lib/jsonTools';
  import { buildCharMap, decodeFromMap, wrapRanges, type Range } from '$lib/textMark';
  import { buildMatcher, findRanges } from '$lib/searchQuery';
  import { searchState } from '$lib/searchState.svelte';
  import { revealLine } from '$lib/reveal.svelte';
  import FindBar from './FindBar.svelte';
  import { parseTemplate, matchAt, replacementFor } from '$lib/replaceTemplate';
  import { findHistory } from '$lib/findHistory';
  import { renameSymbol } from '$lib/rename';
  import { layout } from '$lib/layout.svelte';
  import { resolveLanguage, getLanguageByName, langLabel } from '$lib/langDetect';
  import { ruleRangesByLine, type ColorRule, type RuleRange } from '$lib/highlightRules';
  import { DEFAULT_SETTINGS, rulesFor, type AppSettings } from '$lib/settings';
  import { PALETTE } from '$lib/palette';
  import {
    saveFileAs as saveTauriFileAs, saveBytesAs, errorMessage, workbookPlace, getFileInfo, openExternal, findDefinitions, fileSymbols, resolvePathHint,
    confirmOutsideFile, runInTerminal, type RunPlace, type FileInfo, type Definition, type CodeSymbol, type PathCandidate,
  } from '$lib/tauri';
  import { toolHost } from '$lib/toolbox.svelte';
  import { textToRun, TERMINAL_NAMES, runChoices, runMenu, type RunChoice } from '$lib/runTerminal';
  import { sessions } from '$sessions/bridge.svelte';
  import { addRunButtons } from '$lib/runBlocks';
  import { inSight } from '$lib/controls';
  import { OS, held, isMac, keysOf, label as keyLabel, shortcut, withKey } from '$lib/shortcuts';
  import type { TraceLink } from '$lib/editor/traceLinks';
  import { codeNav, unindexedType, type EditorAction, type FileSymbolEntry, type Place } from '$lib/codeNav.svelte';
  import { omnibox } from '$lib/omnibox.svelte';
  import { hasSymbols } from '$lib/editor/symbolLangs';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import { canLabel, labelWords, tintLayer } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import { labelChoices } from '$lib/labelMenus';
  import { writeText } from '@tauri-apps/plugin-clipboard-manager';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { editEntries } from '$lib/editMenu';
  import { documents } from '$lib/documents.svelte';
  import { saveDocument, saveDocumentAs, saveOnLeave } from '$lib/docActions';
  import { dialog } from '$lib/dialog.svelte';
  import { SYNTAX_TOKENS } from '$lib/syntaxTheme';
  import { headingAt, headingLine, resolveLink } from '$lib/links';
  import Toolbox from './toolbox/Toolbox.svelte';
  import { valueHints as valueHintsExt } from '$lib/editor/valueHints';
  import { invisibles as invisiblesExt } from '$lib/editor/invisibles';
  import { isUntitled } from '$lib/documents.svelte';
  import { fileKinds } from '$lib/fileKind.svelte';
  import { defaultCtx } from '$lib/tools/types';
  import { toolById, runTool as runToolFn } from '$lib/tools/tools';

  interface Props {
    filePath: string | null;
    query: string;
    settings?: AppSettings;
    /** Whether this panel is in the active pane — gates window-level shortcuts. */
    active?: boolean;
    /** True for a dedicated preview tab: always render, never show the source. */
    forcePreview?: boolean;
    /** The tab shown, so the source editor can keep its state per tab. */
    tabId?: string | null;
    onSaveAs?: (newPath: string) => void;
    /** Asks the parent to open a rendered preview of this file in another pane. */
    onOpenPreview?: () => void;
  }

  let {
    filePath, query, settings = DEFAULT_SETTINGS, active = true,
    forcePreview = false, tabId = null, onSaveAs, onOpenPreview,
  }: Props = $props();

  // ---------------------------------------------------------------------------
  // The document — one buffer per file, shared with every other tab showing it
  // (see $lib/documents), so switching tabs keeps unsaved edits. The previous
  // document stays on screen until the next has loaded (no hard flash):
  // `shownPath` is the one actually displayed.
  // ---------------------------------------------------------------------------
  let shownPath = $state<string | null>(null);
  /** The tab `shownPath` is shown for. The editor goes to a tab together with its text: told of the
   *  tab first, it would hold the document before as the new tab's, and take typing for it. */
  let shownTab = $state<string | null>(null);

  $effect(() => {
    const path = filePath;
    const tab = tabId;
    if (!path) { shownPath = null; shownTab = tab; return; }
    const d = documents.docs[path];
    if (!d) untrack(() => documents.ensure(path));
    else if (d.status !== 'loading') { shownPath = path; shownTab = tab; }
  });

  const doc = $derived(shownPath ? documents.docs[shownPath] ?? null : null);
  const loading = $derived(filePath !== null && filePath !== shownPath);
  /** Identity of the displayed text: changes on a document swap or a reload, not on a save. */
  const docKey = $derived(doc ? `${doc.path}\n${doc.generation}` : '');
  /** The text as on disk (or the read error), null until something has loaded. */
  const content = $derived(
    doc && doc.status !== 'loading'
      ? (doc.status === 'error' ? `Could not read file:\n${doc.error}` : doc.diskText)
      : null
  );
  /** Why the buffer can't be edited (too big, not UTF-8, unreadable), if it can't. */
  const readOnly = $derived(doc?.readOnly ?? null);

  // ---------------------------------------------------------------------------
  // Derived basics
  // ---------------------------------------------------------------------------
  const fileName   = $derived(filePath?.split('/').pop() ?? '');
  const isLoading  = $derived(filePath !== null && loading && content === null);
  let holdVeil = $state(false);
  const showLoadingVeil = $derived(filePath !== null && (loading || holdVeil) && content !== null);
  const ext = $derived(fileName.split('.').pop()?.toLowerCase() ?? '');
  const isJson = $derived(fileName.toLowerCase().endsWith('.json'));
  // How the file is rendered, if it is; diagrams by lazy-loaded engines.
  const rendered   = $derived(
    // A preview tab of a .json stays one while its text is no list for a moment, being typed.
    forcePreview && isJson ? 'table' : previewKind(fileName, shownPath === filePath ? doc?.text : undefined),
  );
  const isMarkdown = $derived(rendered === 'markdown');
  const isPuml     = $derived(rendered === 'plantuml');
  const isMermaid  = $derived(rendered === 'mermaid');
  const isTable    = $derived(rendered === 'table');
  /** A table that can be edited, and whose text has its columns coloured; the other tables are JSON. */
  const isCsv      = $derived(editsInPreview(fileName));

  /**
   * What the panel is *showing*, as opposed to what the file *is*. The toolbar
   * is gated on these: a rendered view has no lines, no text flow and no
   * editable buffer, so most source-view actions are meaningless in one and
   * several diagram-only actions take their place.
   */
  const isDocPreview     = $derived(forcePreview && isMarkdown);
  const isDiagramPreview = $derived(forcePreview && (isPuml || isMermaid));
  /** A CSV or a JSON list as a table (OCU-67). */
  const isTablePreview   = $derived(forcePreview && isTable);
  /** Views the document is changed in, so they say when it is unsaved, read-only or changed on disk. */
  const isEditedHere     = $derived(!forcePreview || isCsv);

  // Keep the veil for a short tail after load to mask DOM/layout/highlight swaps.
  $effect(() => {
    if (!filePath) {
      holdVeil = false;
      return;
    }
    if (loading) {
      holdVeil = true;
      return;
    }
    const id = window.setTimeout(() => { holdVeil = false; }, 70);
    return () => window.clearTimeout(id);
  });

  // The editable text; edits go straight into the shared document.
  const editContent = $derived(doc ? (doc.status === 'error' ? content ?? '' : doc.text) : '');
  function setEditContent(v: string) {
    if (shownPath) documents.setText(shownPath, v);
  }

  // Whether there are unsaved changes
  const hasUnsaved = $derived(!!shownPath && documents.isDirty(shownPath));
  // A deleted file can be saved back even without edits — but only on purpose
  // (⌘S, the button, the bar), never by auto-save, which would undo a deletion.
  const canSave = $derived(hasUnsaved || doc?.disk === 'deleted');
  // Unsaved edits a backup brought back after Kairo closed without saving them (OCU-34).
  const restored = $derived(!!shownPath && documents.isRestored(shownPath));

  // ---------------------------------------------------------------------------
  // Rendered preview (markdown → HTML, or PlantUML → SVG)
  //
  // A preview tab shows the same document as the source tab, so it follows the
  // unsaved text as it is typed — in a big document, after a pause in typing,
  // since every render redoes the whole document.
  // ---------------------------------------------------------------------------
  const PREVIEW_DEBOUNCE_FROM = 64 * 1024;
  let renderSource = $state('');
  /** The document (and generation) renderSource was last taken from. */
  let renderedKey = '';
  $effect(() => {
    const text = editContent;
    if (!forcePreview || docKey !== renderedKey || text.length < PREVIEW_DEBOUNCE_FROM) {
      renderedKey = docKey;
      renderSource = text;
      return;
    }
    const id = setTimeout(() => (renderSource = text), 300);
    return () => clearTimeout(id);
  });

  // A Marp deck (`marp: true` in its front matter) previews as slides: rendered
  // by Marp instead of marked, shown in a shadow root that holds the deck's CSS.
  const isMarp = $derived(isDocPreview && isMarpDocument(renderSource));
  /** Marp, loaded with the first deck shown. */
  let marpMod = $state.raw<typeof import('$lib/marp') | null>(null);
  $effect(() => {
    if (isMarp && !marpMod) void import('$lib/marp').then((m) => (marpMod = m));
  });
  const marpOut = $derived(isMarp && marpMod && renderSource ? marpMod.renderMarp(renderSource) : null);

  // Markdown → HTML, with places for its ```mermaid / ```plantuml fences: rendered
  // by their engines, then put into the HTML.
  const mdSource = $derived(forcePreview && isMarkdown && !isMarp ? renderSource : '');
  /** The markdown renderer and the sanitizer, loaded with the first preview. */
  let renderer = $state.raw<typeof import('$lib/render') | null>(null);
  $effect(() => {
    if (forcePreview && !isTable && !renderer) void import('$lib/render').then((m) => (renderer = m));
  });

  // The document's HTML in pieces ($lib/markdown/pieces). A long one is prepared in a worker; until its
  // answer comes, the view keeps what it shows.
  type Shown = import('$lib/markdown/pieces').Prepared & { path: string | null };
  const NOTHING: Shown = { path: null, blocks: [], pieces: [], shell: [] };
  const isLong = $derived(mdSource.length >= FAR_FROM);
  /** Counts what came for code blocks and formulas ($lib/markdown/extras): the document is rendered again. */
  let extras = $state(0);
  $effect(() => {
    if (!isLong) void renderer?.loadExtras(mdSource)?.then(() => extras++);
  });
  const near = $derived.by<Shown | null>(() => {
    void extras;
    return mdSource && renderer && !isLong ? { path: shownPath, ...renderer.renderPieces(mdSource) } : null;
  });
  let far = $state.raw<Shown>(NOTHING);
  $effect(() => {
    if (!isLong) { far = near ?? NOTHING; return; }
    const source = mdSource;
    const path = shownPath;
    let old = false;
    void prepareFar(source).then((p) => { if (!old) far = { path, ...p }; });
    return () => { old = true; };
  });
  const prepared = $derived(near ?? (isLong && far.path === shownPath ? far : NOTHING));
  const basePieces = $derived(isMarp ? [marpOut?.html ?? ''] : prepared.pieces);
  let mdDiagrams = $state<(string | Error | null)[]>([]);
  /** The diagrams' own text: typing around them does not draw them again. */
  const blocksKey = $derived(JSON.stringify(isMarp ? (marpOut?.blocks ?? []) : prepared.blocks));

  // ── Diagrams in light or dark (OCU-31; lib/diagramTheme.svelte.ts) ──
  // The view's own choice (until the app quits), else Settings › Appearance; "follow" is what
  // the notes show. A Marp deck's slides carry their own theme: its diagrams stay light.
  const diagramDefault = $derived<DiagramChoice>(settings.diagramTheme ?? 'follow');
  const diagramChoice = $derived(diagramChoiceFor(tabId, diagramDefault));
  const diagramTheme = $derived(resolveDiagramTheme(diagramChoice, notesAppearance.value));
  const diagramOverridden = $derived(hasDiagramOverride(tabId));
  // The theme each engine draws in, light and dark (Settings › Appearance › Colours; lib/diagramLooks).
  const diagramLooks = $derived<DiagramLooks>(settings.diagramLooks ?? DEFAULT_DIAGRAM_LOOKS);
  // A .mmd/.puml preview that names its own theme is drawn on that theme's card.
  const previewCard = $derived(
    isDiagramPreview ? (ownAppearance(isPuml ? 'plantuml' : 'mermaid', renderSource) ?? diagramTheme) : diagramTheme,
  );
  const diagramCardStyle = $derived(cardStyle(previewCard));
  const showsDiagrams = $derived(isDiagramPreview || (isDocPreview && !isMarp && prepared.blocks.length > 0));

  /** The header's sun or moon: this view's diagrams in light or dark, or following the notes. */
  function chooseDiagramTheme(e: MouseEvent) {
    if (!tabId) return;
    const id = tabId;
    const notes = notesAppearance.value === 'dark' ? 'Dark' : 'Light';
    const pick = (c: DiagramChoice) => () => setDiagramChoice(id, c, diagramDefault);
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void showContextMenu([
      { label: `Follow the Notes (${notes})`, checked: diagramChoice === 'follow', action: pick('follow') },
      { label: 'Light', checked: diagramChoice === 'light', action: pick('light') },
      { label: 'Dark', checked: diagramChoice === 'dark', action: pick('dark') },
    ], { x: r.left, y: r.bottom + 2 });
  }

  /** How wide a tab is here: this view's own choice, else Settings › General. */
  const tabWidth = $derived(tabWidthFor(tabId, settings.tabSize || 2));
  const ownTabWidth = $derived(hasTabWidth(tabId));
  function chooseTabWidth(e: MouseEvent) {
    if (!tabId) return;
    const id = tabId;
    const usual = settings.tabSize || 2;
    const widths = [...new Set([...settings.tabPresets, usual, tabWidth])].sort((a, b) => a - b);
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void showContextMenu([
      ...widths.map((n) => ({ label: `${n} ${n === 1 ? 'Space' : 'Spaces'}${n === usual ? ' (default)' : ''}`, checked: n === tabWidth, action: () => setTabWidth(id, n, usual) })),
      'separator',
      { label: 'Change These Widths…', action: () => void openSettingsWindow({ section: 'general' }) },
    ], { x: r.left, y: r.bottom + 2 });
  }

  $effect(() => {
    const blocks: DiagramBlock[] = JSON.parse(blocksKey);
    if (!blocks.length) { mdDiagrams = []; return; }
    const theme = isMarp ? 'light' : diagramTheme;
    const looks = diagramLooks;
    const stop = new AbortController();
    const id = setTimeout(async () => {
      const results = await Promise.all(
        blocks.map(b =>
          renderDiagramBlock(b, theme, looks, stop.signal)
            .then(svg => svg as string | Error)
            .catch(e => (e instanceof Error ? e : new Error(String(e))))
        )
      );
      if (!stop.signal.aborted) mdDiagrams = results;
    }, 250);
    return () => { stop.abort(); clearTimeout(id); };
  });

  const renderedPieces = $derived.by(() => {
    const how = { zoomable: !isMarp, cards: isMarp ? undefined : blockCards(prepared.blocks, diagramTheme) };
    return basePieces.map((p) => (p.includes('data-diagram=') ? injectDiagramSvgs(p, mdDiagrams, how) : p));
  });

  // A diagram opened large over the preview (its ⤢ button); `block` indexes prepared.blocks.
  let zoomed = $state<{ svg: string; width: string; scale: number; block: number; card: string } | null>(null);
  let zoomEl: HTMLDivElement | undefined = $state();
  $effect(() => { zoomEl?.focus(); });
  function openZoom(button: Element) {
    const box = button.closest('.md-diagram') as HTMLElement | null;
    const svg = box?.querySelector('svg')?.outerHTML;
    if (!box || !svg || !renderer) return;
    zoomed = {
      svg: renderer.sanitizeSvg(svg),
      width: box.style.getPropertyValue('--dw') || 'auto',
      scale: 1.5,
      block: Number(box.dataset.block),
      // The block's own card (a diagram in its own theme), else the view's.
      card: box.style.getPropertyValue('--diagram-card')
        ? `--diagram-card: ${box.style.getPropertyValue('--diagram-card')}; --diagram-ink: ${box.style.getPropertyValue('--diagram-ink')}`
        : '',
    };
  }
  /** The room it takes at its scale: the frame it is in does not grow with what it holds. */
  const zoomedSize = $derived.by(() => {
    const w = parseFloat(zoomed?.width ?? '');
    const box = zoomed?.svg.match(/<svg\b[^>]*?viewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)/i);
    if (!zoomed || !(w > 0) || !box) return 'width: 70vw; height: 60vh';
    const at = (n: number) => Math.ceil(n * zoomed!.scale) + 32; // .diagram-zoom-body's padding
    return `width: ${at(w)}px; height: ${at((w * Number(box[2])) / Number(box[1]))}px`;
  });
  function zoomBy(step: number) {
    if (zoomed) zoomed.scale = Math.min(4, Math.max(0.5, Math.round((zoomed.scale + step) * 100) / 100));
  }
  async function copyZoomedSvg() {
    if (zoomed) await writeText(zoomed.svg).catch((err) => console.error('Copy SVG failed:', err));
  }

  // One diagram of a rendered document (markdown or a Marp deck), by its block
  // index (data-block): exported from the zoom view or its right-click menu.
  const docBlocks = () => (isMarp ? (marpOut?.blocks ?? []) : prepared.blocks);
  /** "notes-diagram2.svg": the diagram's place among the document's diagrams. */
  const blockExportPath = (ext: string, block: number) =>
    exportPath(ext, `-diagram${Number.isInteger(block) ? block + 1 : ''}`);
  async function exportBlockSvg(svg: string, block: number) {
    try { await saveTauriFileAs(blockExportPath('svg', block), svg); }
    catch (err) { flash(`Couldn't export SVG: ${errorMessage(err)}`); }
  }
  async function exportBlockPng(svg: string, block: number) {
    const b = docBlocks()[block];
    const theme = isMarp ? 'light' : diagramTheme;
    const card = b && !isMarp ? (ownAppearance(b.lang, b.code) ?? theme) : theme;
    await savePng(blockExportPath('png', block), b?.lang ?? 'plantuml', b?.code ?? '', svg, card);
  }

  /** Right-click on a diagram in a rendered document. */
  function onDocContextMenu(e: MouseEvent) {
    // composedPath: a deck's diagrams sit in its shadow root.
    const origin = e.composedPath()[0] as Element | null;
    const box = origin?.closest?.('.md-diagram') as HTMLElement | null;
    const shown = box?.querySelector('svg')?.outerHTML;
    if (!box || !shown || !renderer) return;
    e.preventDefault();
    const svg = renderer.sanitizeSvg(shown);
    const block = Number(box.dataset.block);
    const entries: MenuEntry[] = [];
    if (!isMarp) entries.push({ label: 'Open Large', action: () => openZoom(box) }, 'separator');
    entries.push(
      { label: 'Copy SVG', action: () => void writeText(svg).catch((err) => flash(`Couldn't copy: ${errorMessage(err)}`)) },
      { label: 'Export SVG…', action: () => void exportBlockSvg(svg, block) },
      { label: 'Export PNG…', action: () => void exportBlockPng(svg, block) },
    );
    void showContextMenu(entries, pagePoint(e));
  }
  // What is actually injected: a document must never run script (see $lib/sanitize).
  // Piece by piece, in slices when there are many; a document just opened is shown as they come, one
  // that is already on screen changes when all are done.
  let cleaned = $state.raw<{ path: string | null; pieces: string[] }>({ path: null, pieces: [] });
  const keptClean = new Kept();
  $effect(() => {
    const r = renderer;
    if (!isDocPreview || !r) { cleaned = { path: null, pieces: [] }; return; }
    const path = shownPath;
    const fresh = untrack(() => cleaned.path !== path || !cleaned.pieces.length);
    const show = (pieces: string[]) => { cleaned = { path, pieces }; };
    return inSlices(renderedPieces, (p) => keptClean.get(p, () => r.sanitizeHtml(p)),
      (all) => { keptClean.turn(); show(all); }, fresh ? show : undefined).stop;
  });
  const safePieces = $derived(isDocPreview && cleaned.path === shownPath ? cleaned.pieces : []);

  // Standalone Mermaid files (.mmd / .mermaid)
  let mermaidSvg   = $state<string | null>(null);
  let mermaidError = $state<string | null>(null);

  $effect(() => {
    if (!(forcePreview && isMermaid)) return;
    const src = renderSource;
    const theme = diagramTheme;
    const look = lookFor(diagramLooks, 'mermaid', theme);
    const stop = new AbortController();
    const id = setTimeout(() => {
      drawDiagram('mermaid', src, { theme, look, signal: stop.signal })
        .then(svg => { if (!stop.signal.aborted) { mermaidSvg = svg; mermaidError = null; } })
        .catch(e  => { if (!stop.signal.aborted) mermaidError = String(e?.message ?? e); });
    }, 250);
    return () => { stop.abort(); clearTimeout(id); };
  });

  // PlantUML render — lazy, debounced, keeps previous SVG visible while re-rendering.
  let pumlSvg       = $state<string | null>(null);
  let pumlError     = $state<string | null>(null);
  let pumlRendering = $state(false);

  // Multi-page: split the source at `newpage` directives; one page rendered at a time.
  const pumlPages = $derived(isPuml && forcePreview ? splitPlantUmlPages(renderSource) : [renderSource]);
  let pumlPage = $state(0);
  // Keep the current page in range as the source (page count) changes.
  $effect(() => { if (pumlPage > pumlPages.length - 1) pumlPage = Math.max(0, pumlPages.length - 1); });

  function prevPumlPage() { pumlPage = Math.max(0, pumlPage - 1); }
  function nextPumlPage() { pumlPage = Math.min(pumlPages.length - 1, pumlPage + 1); }

  $effect(() => {
    if (!(forcePreview && isPuml)) return;
    const src = pumlPages[Math.min(pumlPage, pumlPages.length - 1)] ?? renderSource;
    const theme = diagramTheme;
    const look = lookFor(diagramLooks, 'plantuml', theme);
    const stop = new AbortController();
    pumlRendering = true;
    const id = setTimeout(() => {
      drawDiagram('plantuml', src, { theme, look, signal: stop.signal })
        .then(svg => { if (!stop.signal.aborted) { pumlSvg = svg; pumlError = null; pumlRendering = false; } })
        .catch(e  => { if (!stop.signal.aborted) { pumlError = String(e?.message ?? e); pumlRendering = false; } });
    }, 250);
    return () => { stop.abort(); clearTimeout(id); };
  });

  // Both diagram engines feed one view; these collapse the two sets of state so
  // the template, the export actions and the navigator rail don't care which.
  const previewSvg   = $derived(isPuml ? pumlSvg : isMermaid ? mermaidSvg : null);
  const safeSvg      = $derived(previewSvg && renderer ? renderer.sanitizeSvg(previewSvg) : null);
  const previewError = $derived(isPuml ? pumlError : isMermaid ? mermaidError : null);
  const diagramHtml  = $derived(
    previewError ? `<pre class="puml-error selectable">${escHtml(previewError)}</pre>`
      : safeSvg ? `<div class="puml-svg selectable">${safeSvg}</div>`
      : '<div class="puml-msg">Rendering diagram…</div>',
  );

  // The language: for the editor's grammar, and for the details drawer. From the
  // extension, else sniffed from the text (.conf, .txt, no extension at all).
  const hlLanguage = $derived(resolveLanguage(fileName, content));

  // For the details drawer: whether the format came from the extension or from
  // sniffing the contents, so the drawer can say which.
  const langFromExt   = $derived(getLanguageByName(fileName));
  const formatLabel   = $derived(langLabel(hlLanguage));
  const formatDetected = $derived(hlLanguage !== null && langFromExt === null);

  // ---------------------------------------------------------------------------
  // JSON tools — validate + format
  // ---------------------------------------------------------------------------
  let jsonError      = $state<JsonError | null>(null);
  let jsonValidFlash = $state(false);
  const jsonErrorLine = $derived(jsonError ? jsonError.line - 1 : -1);

  // Clear a stale error when the document is edited (line numbers shift).
  $effect(() => { void editContent; jsonError = null; });

  function validateJsonNow() {
    const err = validateJson(editContent);
    jsonError = err;
    if (!err) {
      jsonValidFlash = true;
      setTimeout(() => { jsonValidFlash = false; }, 1400);
    }
  }

  /**
   * The toolbox's Validate JSON, on a selection or the whole document of any
   * file: an error shows in the bar and marks its line, as for a .json file.
   */
  function onToolCheck(r: { ok: boolean; message: string; line?: number; col?: number; whole: boolean }) {
    if (r.ok || r.line === undefined) {
      jsonError = null;
      if (r.ok) {
        jsonValidFlash = true;
        setTimeout(() => { jsonValidFlash = false; }, 1400);
      }
      flash(r.ok ? `${r.whole ? 'The document' : 'The selection'} is valid JSON` : r.message);
      return;
    }
    jsonError = { line: r.line, col: r.col ?? 1, message: r.whole ? r.message : `${r.message} (in the selection)` };
  }

  /** Toggle: minified → pretty (tabSize spaces), otherwise → minified. The toolbox's JSON tools do the work. */
  async function formatJson() {
    const text = editContent;
    const tool = toolById(isMinifiedJson(text) ? 'json.format' : 'json.minify');
    if (!tool) return;
    const out = await runToolFn(tool, text, defaultCtx({ fileName, tabSize: tabWidth }));
    if (out.type === 'text') setEditContent(out.text);
    else jsonError = validateJson(text);
  }

  // Scroll the error line into view when a validation error appears.
  $effect(() => {
    if (jsonErrorLine < 0) return;
    codeEditor?.scrollToLine(jsonErrorLine);
  });

  // ---------------------------------------------------------------------------
  // Toolbar auto-collapse
  //
  // The action buttons share the header with the breadcrumb path. Once they'd
  // take more than `settings.toolbarCollapseThreshold`% of that header, they
  // fold behind a ⋯ button; clicking it expands them until the pointer leaves.
  // ---------------------------------------------------------------------------
  let headerW      = $state(0);
  let toolsW       = $state(0);   // natural width (measured even while collapsed)
  let tempExpanded = $state(false);

  const collapseRatio = $derived(
    Math.min(100, Math.max(5, settings.toolbarCollapseThreshold ?? 25)) / 100
  );
  const shouldCollapse = $derived(headerW > 0 && toolsW > 0 && toolsW > headerW * collapseRatio);
  /** The file's labels, beside its name; the page leans to the highest one's colour. */
  const ownLabels = $derived(canLabel(filePath) ? labels.of(filePath) : []);
  const pageTint = $derived(canLabel(filePath) ? tintLayer(labels.look(filePath)) : null);
  function chooseLabels(e: MouseEvent & { currentTarget: HTMLElement }) {
    if (!canLabel(filePath)) return;
    const r = e.currentTarget.getBoundingClientRect();
    void showContextMenu(labelChoices(filePath), { x: r.left, y: r.bottom + 2 });
  }
  const isCollapsed    = $derived(shouldCollapse && !tempExpanded);
  // Drop the temporary expansion as soon as there's room again.
  $effect(() => { if (!shouldCollapse && tempExpanded) tempExpanded = false; });
  // Leave the width unset until measured, so the buttons aren't hidden on first paint.
  const toolsClipStyle = $derived(toolsW === 0 ? '' : `width:${isCollapsed ? 0 : toolsW}px`);

  // ---------------------------------------------------------------------------
  // Document info drawer
  // ---------------------------------------------------------------------------
  let infoOpen  = $state(false);
  let fileInfo  = $state<FileInfo | null>(null);
  let infoError = $state<string | null>(null);
  /** Measured height of the drawer content — drives the open height. */
  let drawerH   = $state(0);

  // (Re)load details whenever the drawer is open and the document changes.
  $effect(() => {
    if (!infoOpen || !filePath) return;
    const path = filePath;
    void docKey;     // refresh after the file is reloaded…
    void doc?.mtime; // …or saved
    let cancelled = false;
    fileInfo = null;
    infoError = null;
    getFileInfo(path)
      .then(i => { if (!cancelled) fileInfo = i; })
      .catch(e => { if (!cancelled) infoError = `Could not read file details: ${e}`; });
    return () => { cancelled = true; };
  });

  function humanSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    const units = ['KB', 'MB', 'GB', 'TB'];
    let v = bytes / 1024;
    let i = 0;
    while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
    return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
  }

  /** Field key currently showing the "copied" tick, if any. */
  let copiedField = $state<string | null>(null);

  async function copyValue(text: string, field: string) {
    try {
      await navigator.clipboard.writeText(text);
      copiedField = field;
      setTimeout(() => { if (copiedField === field) copiedField = null; }, 1400);
    } catch {
      infoError = 'Could not access the clipboard.';
    }
  }

  function fmtDate(secs: number | null): string {
    if (!secs) return '—';
    return new Date(secs * 1000).toLocaleString(undefined, {
      year: 'numeric', month: 'short', day: '2-digit',
      hour: '2-digit', minute: '2-digit', second: '2-digit',
    });
  }

  // The delimiter is read from the text only while its columns are coloured.
  const csvDelimiter = $derived(isCsv && !forcePreview && settings.rainbowCsv ? delimiterOf(editContent) : null);

  function escHtml(s: string): string {
    return s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  // ---------------------------------------------------------------------------
  // Sidebar search terms (passive highlight when no doc search active)
  // ---------------------------------------------------------------------------
  // The sidebar's query, matched the way the sidebar search matched it.
  const queryMatcher = $derived(buildMatcher(query, searchState.options));

  // ---------------------------------------------------------------------------
  // In-document search
  // ---------------------------------------------------------------------------
  let docQuery = $state('');
  let showDocSearch = $state(false);
  let wrapText     = $state(false);
  /**
   * The right-hand rail. One toggle, three renderings: the minimap in the source
   * view, the outline in a markdown preview, the thumbnail navigator in a
   * diagram preview — all answering "where am I in this document?".
   */
  let showRail     = $state(false);
  const railName = $derived(
    isDocPreview ? 'outline' : isDiagramPreview ? 'diagram map' : 'minimap'
  );
  /** Markdown preview: drop the 780px prose measure and use the full column. */
  let fullWidth    = $state(false);
  // The document's element, in its sealed frame ($lib/sealed).
  let mdViewEl = $state.raw<HTMLElement | undefined>();
  let diagramViewEl = $state.raw<HTMLElement | undefined>();
  let findBar = $state<ReturnType<typeof FindBar> | undefined>();
  /** The find bar's replace row is open, and what it replaces with (kept across documents). */
  let showReplace = $state(false);
  let replaceText = $state('');
  /** Find looks only in the text that was selected when this was turned on. */
  let inSelection = $state(false);

  // Reset the view's modes when another document swaps in (not merely when the
  // path changes), to avoid visible jumps while the previous file is still on
  // screen. The editor keeps each tab's own scroll position.
  $effect(() => {
    void shownPath; // a document swap; a reload from disk keeps the reader's place
    pumlSvg = null;
    pumlError = null;
    pumlPage = 0;
    mermaidSvg = null;
    mermaidError = null;
    mdDiagrams = [];
    docQuery = '';
    showDocSearch = false;
    inSelection = false;
    picker = null;
    codeSymbols = [];
    wrapText = false;
    fullWidth = false;
    outline = [];
    activeHeadingId = null;
  });

  const docMatcher = $derived(buildMatcher(docQuery, searchState.options));

  // The find bar's query takes over highlight + navigation when present.
  const activeMatcher = $derived(docQuery.trim() ? docMatcher : queryMatcher);
  const hasTerms = $derived(activeMatcher.regexes.length > 0);

  // Markdown preview: hits are found in the *rendered* text, so the count
  // reflects what is on screen rather than the markup behind it (a heading's
  // `## ` prefix, a link's URL, a fence's language tag).
  // Gated on there being terms: without it every keystroke in the source pane
  // would walk the whole rendered document twice for nothing.
  const keptText = new Kept();
  const docTexts = $derived.by(() => {
    if (!hasTerms) return [];
    const texts = safePieces.map((p) => keptText.get(p, () => decodeFromMap(p, buildCharMap(p))));
    keptText.turn();
    return texts;
  });
  const docText    = $derived(docTexts.join(''));
  const docHits    = $derived(isDocPreview ? findRanges(docText, activeMatcher) : []);

  let currentMatchIdx = $state(0);
  /** What the CodeMirror editor reports about find hits (it finds them itself). */
  let cmHits = $state<{ count: number; lines: number[]; currentLine: number }>({ count: 0, lines: [], currentLine: -1 });
  let tableView = $state<ReturnType<typeof TableView> | undefined>();
  let workbookView = $state<ReturnType<typeof WorkbookView> | undefined>();
  let tableHits = $state(0);
  const totalMatches  = $derived(isDocPreview ? docHits.length : isTablePreview ? tableHits : cmHits.count);

  // Reset cursor on query / file change
  $effect(() => { void docQuery; void query; void filePath; void searchState.options; currentMatchIdx = 0; });

  // A search hit clicked in the sidebar: once this (active) editor shows that
  // file, go to its line and make the hit there the current one.
  $effect(() => {
    const req = revealLine.pending;
    if (!req || !active || req.path !== shownPath || doc?.status !== 'ready') return;
    revealLine.pending = null;
    if (req.heading) { goToHeading(req.path, req.heading); return; }
    if (isTablePreview) {
      const { path, line } = req;
      const landed = (at: boolean | number | undefined) => {
        if (at === false) flash('That row is hidden by the filters');
        else if (typeof at === 'number') currentMatchIdx = at;
      };
      if (isWorkbook(path)) {
        void workbookPlace(path, line).then(async (place) => {
          if (place && shownPath === path) landed(await workbookView?.showRow(...place));
        }, (err) => flash(errorMessage(err)));
      } else requestAnimationFrame(() => landed(tableView?.showLine(line)));
      return;
    }
    // After the editor has taken the document (its own effects run alongside).
    requestAnimationFrame(() => {
      if (req.col !== undefined) {
        codeEditor?.revealAt(req.line, req.col, req.len ?? 0);
        return;
      }
      const idx = codeEditor?.revealLine(req.line - 1) ?? -1;
      if (idx >= 0) currentMatchIdx = idx;
    });
  });
  /** The heading a link names, in the source or in the preview, once that is there. */
  function goToHeading(path: string, name: string) {
    const until = performance.now() + 4000;
    const look = () => {
      if (shownPath !== path) return;
      if (!isDocPreview) {
        const line = headingLine(editContent, name);
        if (line) codeEditor?.revealLine(line - 1);
        else flash(`No heading “${name}” in this file`);
        return;
      }
      const all = shownWhole && cleaned.path === path ? [...(docRoot()?.querySelectorAll('h1,h2,h3,h4,h5,h6') ?? [])] : [];
      const el = all[headingAt(all.map((h) => h.textContent ?? ''), name)];
      if (el) el.scrollIntoView({ block: 'start' });
      else if (performance.now() < until) setTimeout(look, 80);
      else flash(`No heading “${name}” in this file`);
    };
    setTimeout(look, 40);
  }
  // Editing can shrink the hit list under a stationary cursor — otherwise the
  // counter reads "5/3" and the current mark disappears.
  $effect(() => { if (currentMatchIdx >= totalMatches) currentMatchIdx = 0; });

  // ---------------------------------------------------------------------------
  // Zoom
  // ---------------------------------------------------------------------------
  const MIN_FONT_SIZE = 4;
  const MAX_FONT_SIZE = 48;
  let zoomDelta = $state(0);
  const effectiveFontSize = $derived(
    Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, settings.fontSize + zoomDelta))
  );
  // Line height in whole pixels, so every line sits on the pixel grid.
  const rowH = $derived(Math.round(effectiveFontSize * settings.lineHeight));
  // Zoom factor for preview content (markdown, diagrams) — 1 at 100%. The same
  // zoomDelta that resizes the source view drives it, so ⌘±, ⌘0, ⌘-wheel and the
  // reset button all work identically in a preview.
  const zoomScale = $derived(effectiveFontSize / settings.fontSize);

  // The source editor scrolls to its own current hit. The markdown preview has
  // no line numbers to compute from: the hit is marked in the HTML, so scroll
  // to the mark itself.
  let scrolledToHit = '';
  $effect(() => {
    const hit = isDocPreview ? docHits[currentMatchIdx] : undefined;
    if (!hit) { scrolledToHit = ''; return; }
    void shownParts;
    if (!shownWhole) return;
    // Once for each hit: a long document's marks arrive in parts, and nothing pulls the reader back.
    const key = `${docQuery}\n${query}\n${currentMatchIdx}\n${hit.start}`;
    if (key === scrolledToHit) return;
    tick().then(() => {
      const mark = docRoot()?.querySelector('.find-hit.current');
      if (!mark) return;
      scrolledToHit = key;
      mark.scrollIntoView({ block: 'center' });
    });
  });

  function prevMatch() { if (totalMatches) currentMatchIdx = (currentMatchIdx - 1 + totalMatches) % totalMatches; }
  function nextMatch() { if (totalMatches) currentMatchIdx = (currentMatchIdx + 1) % totalMatches; }

  // ---------------------------------------------------------------------------
  // Find and replace (the find bar's second row) — source editor only
  // ---------------------------------------------------------------------------
  /** Whether the find bar can replace here: see FindBar's `editable`. */
  const findEditable = $derived<'yes' | 'readonly' | 'none'>(
    isDocPreview || isDiagramPreview || isTablePreview ? 'none' : readOnly ? 'readonly' : 'yes'
  );
  // Over a preview there is no editor to keep a selection scope in.
  $effect(() => { if (findEditable === 'none') inSelection = false; });

  function openFind(withReplace: boolean) {
    showDocSearch = true;
    if (withReplace && findEditable !== 'none') showReplace = true;
    tick().then(() => {
      if (withReplace && showReplace && docQuery.trim()) findBar?.focusReplace();
      else findBar?.focusFind();
    });
  }

  function closeFind() {
    if (docQuery.trim()) findHistory.push(docQuery);
    if (inSelection) {
      codeEditor?.setFindInSelection(false);
      inSelection = false;
    }
    showDocSearch = false;
    docQuery = '';
  }

  /** What each hit becomes: the replace field's template, applied to that hit's match. */
  function replacementMaker(): (doc: string, hit: Hit, n: number) => string {
    const tpl = parseTemplate(replaceText, searchState.options.regex);
    const re = docMatcher.isRegex ? docMatcher.regexes[0] ?? null : null;
    const keepCase = searchState.preserveCase;
    return (doc, hit, n) => replacementFor(tpl, matchAt(re, doc, hit.from, hit.to), n, keepCase);
  }

  // Replace acts on the find bar's own query only, never on hits highlighted
  // for the sidebar's search.
  const canReplace = () => findEditable === 'yes' && !!docQuery.trim() && !docMatcher.error && totalMatches > 0;

  function replaceCurrent() {
    if (!canReplace() || !codeEditor) return;
    const make = replacementMaker();
    const n = currentMatchIdx + 1;
    const { next } = codeEditor.replaceHits(currentMatchIdx, (doc, hit) => make(doc, hit, n));
    currentMatchIdx = next;
  }

  function replaceAllMatches() {
    if (!canReplace() || !codeEditor) return;
    const { count } = codeEditor.replaceHits('all', replacementMaker());
    currentMatchIdx = 0;
    if (count) flash(`Replaced ${count} ${count === 1 ? 'match' : 'matches'}${inSelection ? ' in the selection' : ''}`);
  }

  function selectAllMatches() {
    if (findEditable === 'none' || !codeEditor) return;
    const n = codeEditor.selectHits(currentMatchIdx);
    if (n > 1) flash(`${n} cursors`);
  }

  function toggleInSelection() {
    if (!codeEditor) return;
    if (inSelection) {
      codeEditor.setFindInSelection(false);
      inSelection = false;
    } else if (codeEditor.setFindInSelection(true)) {
      inSelection = true;
      currentMatchIdx = 0;
    } else {
      flash('Select the text to search in first');
    }
  }

  function adjustZoom(step: number) {
    const minDelta = MIN_FONT_SIZE - settings.fontSize;
    const maxDelta = MAX_FONT_SIZE - settings.fontSize;
    zoomDelta = Math.max(minDelta, Math.min(maxDelta, zoomDelta + step));
  }

  function resetZoom() {
    zoomDelta = 0;
  }

  // ⌘-wheel zoom (Ctrl on Linux). Shared by the source view and every preview so the gesture is
  // uniform; without it the event falls through to normal scrolling.
  function onZoomWheel(e: WheelEvent) {
    if (!held(e)) return;
    e.preventDefault();
    adjustZoom(e.deltaY < 0 ? 1 : -1);
  }

  // ---------------------------------------------------------------------------
  // Markdown preview outline
  // ---------------------------------------------------------------------------
  let outline = $state<{ id: string; level: number; text: string }[]>([]);
  let activeHeadingId = $state<string | null>(null);
  /** The heading elements behind `outline` — kept for cheap position reads. */
  let headingEls: Element[] = [];

  // Built from the rendered DOM rather than by scanning the markdown: setext
  // headings, embedded HTML and inline code inside a title all come out right,
  // and it yields the element to scroll to for free. Ids are (re)assigned after
  // every change, as the nodes of what changed are new.
  $effect(() => {
    if (!isDocPreview) { outline = []; headingEls = []; return; }
    void previewPieces;
    void shownParts;
    const el = mdViewEl;
    if (!el) return;
    // A deck's outline is its slides, titled by their first heading.
    const deck = isMarp ? marpRoot : null;
    if (isMarp && !deck) return;
    let cancelled = false;
    tick().then(() => {
      if (cancelled) return;
      if (deck) {
        const slides = Array.from(deck.querySelectorAll('svg[data-marpit-svg]'));
        slides.forEach((s, i) => { s.id = `ks-${i}`; });
        headingEls = slides;
        outline = slides.map((s, i) => {
          const title = s.querySelector('h1,h2,h3,h4,h5,h6')?.textContent?.trim()
            || s.textContent?.trim().replace(/\s+/g, ' ').slice(0, 60)
            || 'Untitled';
          return { id: s.id, level: 1, text: `${i + 1}. ${title}` };
        });
        return;
      }
      const hs = Array.from(el.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6'));
      hs.forEach((h, i) => { if (!h.id || /^kh-\d+$/.test(h.id)) h.id = `kh-${i}`; });
      headingEls = hs;
      outline = hs
        .map(h => ({ id: h.id, level: Number(h.tagName[1]) || 1, text: h.textContent?.trim() ?? '' }))
        .filter(h => h.text);
    });
    return () => { cancelled = true; };
  });

  // Which heading the reader is under — the outline's answer to the minimap's
  // viewport box. rAF-throttled: it does a layout read per heading.
  $effect(() => {
    const el = mdViewEl;
    if (!isDocPreview || !el) return;
    void outline;
    let raf = 0;
    const update = () => {
      raf = 0;
      const base = el.getBoundingClientRect().top;
      let cur: string | null = headingEls[0]?.id ?? null;
      for (const h of headingEls) {
        if (h.getBoundingClientRect().top - base <= 12) cur = h.id;
        else break;
      }
      activeHeadingId = cur;
    };
    const onScroll = () => { if (!raf) raf = requestAnimationFrame(update); };
    update();
    el.addEventListener('scroll', onScroll, { passive: true });
    return () => { el.removeEventListener('scroll', onScroll); cancelAnimationFrame(raf); };
  });

  function scrollToHeading(id: string) {
    const el = mdViewEl;
    const node = headingEls.find(h => h.id === id);
    if (!el || !node) return;
    const delta = node.getBoundingClientRect().top - el.getBoundingClientRect().top;
    el.scrollTo({ top: el.scrollTop + delta - 8, behavior: 'smooth' });
  }

  // ---------------------------------------------------------------------------
  // Preview actions (diagram fit / export, document export)
  // ---------------------------------------------------------------------------
  /**
   * Scale the diagram so it just fits the column. Measured from what is actually
   * on screen and applied as a ratio to the current zoom, so it lands correctly
   * regardless of how the CSS around the SVG resolves its width.
   */
  function fitDiagramToWidth() {
    const view = diagramViewEl;
    const svgEl = view?.querySelector('svg');
    if (!view || !svgEl) return;
    const shown = svgEl.getBoundingClientRect().width;
    const avail = view.clientWidth - 80; // .puml-view padding + card padding
    if (!shown || avail <= 0) return;
    const delta = settings.fontSize * (zoomScale * (avail / shown) - 1);
    zoomDelta = Math.max(MIN_FONT_SIZE - settings.fontSize,
                Math.min(MAX_FONT_SIZE - settings.fontSize, delta));
  }

  let copiedSvg = $state(false);

  async function copyDiagramSvg() {
    if (!safeSvg) return;
    try {
      await navigator.clipboard.writeText(safeSvg);
      copiedSvg = true;
      setTimeout(() => { copiedSvg = false; }, 1400);
    } catch { /* clipboard refused — nothing useful to report from a toolbar */ }
  }

  /** Sibling path for an export, with a new extension (just the name for an unsaved document). */
  function exportPath(ext: string, suffix = ''): string {
    const dir = (filePath ?? '').split('/').slice(0, -1).join('/');
    const name = `${fileName.replace(/\.[^.]+$/, '') || 'untitled'}${suffix}.${ext}`;
    return dir ? `${dir}/${name}` : name;
  }

  /** A multi-page PlantUML diagram exports the page on screen. */
  const pageSuffix = () => (isPuml && pumlPages.length > 1 ? `-page${pumlPage + 1}` : '');

  async function exportDiagramSvg() {
    if (!safeSvg) return;
    try { await saveTauriFileAs(exportPath('svg', pageSuffix()), safeSvg); }
    catch (err) { flash(`Couldn't export SVG: ${errorMessage(err)}`); }
  }

  async function exportDiagramPng() {
    if (!safeSvg) return;
    await savePng(exportPath('png', pageSuffix()), isMermaid ? 'mermaid' : 'plantuml', renderSource, safeSvg, previewCard);
  }

  /** Right-click on a .mmd / .puml preview: the toolbar's diagram actions, which a narrow column folds behind ⋯. */
  function onDiagramContextMenu(e: MouseEvent) {
    const svg = safeSvg;
    if (!svg) return;
    e.preventDefault();
    void showContextMenu([
      { label: 'Fit to Width', action: fitDiagramToWidth },
      'separator',
      // The plugin's clipboard: a native menu click is not a page gesture, which WebKit's own API may require.
      { label: 'Copy SVG', action: () => void writeText(svg).catch((err) => flash(`Couldn't copy: ${errorMessage(err)}`)) },
      { label: 'Export SVG…', action: () => void exportDiagramSvg() },
      { label: 'Export PNG…', action: () => void exportDiagramPng() },
    ], pagePoint(e));
  }

  /**
   * Draw a diagram as PNG (see $lib/diagramPng) and ask where to save it. As shown: a deck's
   * diagrams are light; the others in the view's theme and look, on their card.
   */
  async function savePng(path: string, lang: 'mermaid' | 'plantuml', source: string, svg: string, card: 'light' | 'dark') {
    const theme = isMarp ? 'light' : diagramTheme;
    const look = lookFor(diagramLooks, lang, theme);
    try { await saveBytesAs(path, await diagramPng(lang, source, svg, { theme, look, background: DIAGRAM_CARD[card].card })); }
    catch (err) { flash(`Couldn't export PNG: ${errorMessage(err)}`); }
  }

  /** The code colours, as Kairo classic has them: the reader's browser has no scheme of ours. */
  const codeRules = (as: 'light' | 'dark') => SYNTAX_TOKENS.map((t) => `.doc .${t.varName} { color: ${t[as]}; }`).join('\n');
  // Minimal stylesheet so an exported document reads like the preview without
  // depending on the app's theme variables.
  const EXPORT_CSS = `
:root { color-scheme: light dark; }
body { margin: 0; background: #fff; color: #1a1a1e; }
.doc {
  max-width: 820px; margin: 0 auto; padding: 40px 24px;
  font: 16px/1.7 -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
}
.doc h1, .doc h2, .doc h3, .doc h4, .doc h5, .doc h6 { margin: 1.4em 0 .5em; font-weight: 600; line-height: 1.3; }
.doc h1 { font-size: 1.9em; } .doc h2 { font-size: 1.45em; } .doc h3 { font-size: 1.2em; }
.doc h4, .doc h5, .doc h6 { font-size: 1em; }
.doc h6 { color: #55555f; }
.doc { overflow-wrap: break-word; }
.doc kbd { font: .8em ui-monospace, SFMono-Regular, Menlo, monospace; padding: 1px 5px; border: 1px solid #d7d7de; border-bottom-width: 2px; border-radius: 4px; background: #f2f2f5; }
.doc p { margin: .7em 0; }
.doc a { color: #0a66c2; }
.doc code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: .875em;
  background: #f2f2f5; padding: 1px 5px; border-radius: 3px; }
.doc pre { background: #f2f2f5; padding: 12px 16px; border-radius: 6px; overflow-x: auto; }
.doc pre code { background: none; padding: 0; }
.doc blockquote { margin: 0; padding: 0 0 0 16px; border-left: 3px solid #d7d7de; color: #55555f; }
.doc table { border-collapse: collapse; margin: 1em 0; }
.doc th, .doc td { border: 1px solid #d7d7de; padding: 6px 10px; font-size: .95em; }
.doc th { background: #f2f2f5; font-weight: 600; }
.doc dt { font-weight: 600; } .doc dd { margin: 0 0 .7em 1.5em; }
.doc .md-math { margin: 1em 0; overflow-x: auto; text-align: center; }
.doc .md-footnote { line-height: 0; } .doc .md-footnote a, .doc .md-footnotes a[href^="#footnote-ref"] { text-decoration: none; }
.doc .md-footnotes { margin-top: 2em; border-top: 1px solid #d7d7de; font-size: .92em; }
${codeRules('light')}
.doc hr { border: none; border-top: 1px solid #d7d7de; margin: 1.5em 0; }
.doc img, .doc svg { max-width: 100%; height: auto; }
.doc li:has(> input[type="checkbox"]:first-child) { list-style: none; }
.doc .md-alert { --alert: #0969da; margin: 1em 0; padding: 8px 14px; border-left: 3px solid var(--alert); border-radius: 0 4px 4px 0; background: color-mix(in srgb, var(--alert) 9%, transparent); }
.doc .md-alert-tip { --alert: #1a7f37; } .doc .md-alert-important { --alert: #8250df; }
.doc .md-alert-warning { --alert: #9a6700; } .doc .md-alert-caution { --alert: #d1242f; }
.doc .md-alert > :last-child { margin-bottom: 0; }
.doc .md-alert-title { margin: 0 0 4px; color: var(--alert); font-weight: 600; }
.doc li > input[type="checkbox"]:first-child { margin: 0 0.45em 0 -1.35em; }
@media (prefers-color-scheme: dark) {
  body { background: #17171b; color: #e6e6ea; }
  .doc code, .doc pre, .doc th, .doc kbd { background: #232329; }
  .doc kbd { border-color: #3a3a44; }
  .doc blockquote { border-left-color: #3a3a44; color: #a0a0ab; }
  .doc h6 { color: #a0a0ab; }
  .doc th, .doc td, .doc hr { border-color: #3a3a44; }
  .doc a { color: #6fb3ff; }
  .doc .md-footnotes { border-color: #3a3a44; }
${codeRules('dark')}
}
`.trim();

  /** Standalone HTML of the rendered document — styles inlined, app not needed. */
  async function exportRenderedHtml() {
    const r = renderer;
    if (!filePath || !r || !renderedPieces.length) return;
    const safe = renderedPieces.map((p) => r.sanitizeHtml(p))
      .join('');
    if (!safe) return;
    // A deck exports as its slides with Marp's CSS; images keep their relative paths.
    const mod = marpMod;
    const deck = isMarp && mod && marpOut;
    // Diagrams keep the card they were drawn for (light or dark), whatever the reader's page is.
    const card = `.md-diagram { background: var(--diagram-card, ${DIAGRAM_CARD[diagramTheme].card}); padding: 14px; border-radius: 6px; margin: 1em 0; overflow-x: auto; }`;
    const css = deck ? mod.cssForStyleTag(mod.MARP_PAGE_CSS + '\n' + deck.css) : `${EXPORT_CSS}\n${card}`;
    // The diagrams' zoom buttons only work inside the app.
    const html = safe.replace(/<button[^>]*class="md-diagram-zoom"[^>]*>[^<]*<\/button>/g, '');
    const body = deck ? html : `<article class="doc">\n${html}\n</article>`;
    const doc = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escHtml(fileName)}</title>
<style>
${css}
</style>
</head>
<body>
${body}
</body>
</html>
`;
    try { await saveTauriFileAs(exportPath('html'), doc); }
    catch (err) { console.error('Export HTML failed:', err); }
  }

  async function saveFile() {
    if (!shownPath || !canSave || readOnly) return;
    await saveDocument(shownPath);
  }

  /** Auto-save on focus loss: real edits only. */
  function autoSave() {
    if (settings.autoSaveOnBlur && shownPath) void saveOnLeave(shownPath);
  }

  /** "Changed on disk" bar: take the disk version, losing the edits. */
  async function reloadFromDisk() {
    const path = shownPath;
    if (!path) return;
    const ok = await dialog.confirm(`Reload “${fileName}” from disk and lose your edits?`, { okLabel: 'Reload', danger: true });
    if (ok) await documents.reload(path);
  }

  /** The restored notice's Revert: the file as saved, losing the edits that came back. */
  async function revertToSaved() {
    const path = shownPath;
    if (!path) return;
    const ok = await dialog.confirm(`Discard your changes to “${fileName}”?`, { okLabel: 'Revert', danger: true });
    if (ok) documents.revert(path);
  }

  async function saveAs() {
    if (!shownPath || readOnly) return;
    const newPath = await saveDocumentAs(shownPath);
    if (newPath) onSaveAs?.(newPath);
  }

  /**
   * Links in a rendered document never navigate this window: web links open in
   * the browser, #anchors scroll the preview, and relative links to another
   * file open it in a tab. (A click handler, because the CSP and the backend's
   * navigation guard only block — they can't redirect.)
   */
  function onPreviewLinkClick(e: MouseEvent) {
    // composedPath: a click inside a deck's shadow root is retargeted to its host.
    const origin = e.composedPath()[0] as Element | null;
    const zoomButton = origin?.closest?.('.md-diagram-zoom');
    if (zoomButton && e.type === 'click') { openZoom(zoomButton); return; }
    const a = origin?.closest?.('a, area');
    if (!a) return;
    e.preventDefault();
    const target = resolveLink(a.getAttribute('href') ?? a.getAttribute('xlink:href'), filePath);
    if (!target || e.type === 'auxclick') return;
    if (target.kind === 'external') {
      openExternal(target.url).catch(err => console.error('Could not open link:', err));
    } else if (target.kind === 'anchor') {
      // marked doesn't give headings ids: they go by their text, as on GitHub.
      const el = docRoot()?.querySelector<HTMLElement>(`[id="${CSS.escape(target.id)}"]`)
        ?? headingEls[headingAt(headingEls.map((h) => h.textContent ?? ''), target.id)];
      el?.scrollIntoView({ block: 'start', behavior: 'smooth' });
    } else {
      const wiki = a.getAttribute('data-wiki');
      if (wiki) void openWikiLink(wiki, target.heading);
      else openAtHeading(target.path, target.heading);
    }
  }

  function openAtHeading(path: string, heading?: string) {
    layout.openFile(path);
    if (heading) revealLine.requestHeading(path, heading);
  }

  /** `[[name]]`: the note of that name beside this one or in a folder above it, else in any indexed folder. */
  async function openWikiLink(name: string, heading?: string) {
    let found: PathCandidate[];
    try {
      found = await resolvePathHint(name, shownPath);
    } catch (e) {
      return flash(`Couldn't look up ${name}: ${e}`);
    }
    if (!found.length) return flash(`No file named ${name}`);
    const open = async (c: PathCandidate) => {
      if (c.inside || (await confirmOutsideFile(c.path).catch(() => false))) openAtHeading(c.path, heading);
    };
    if (found.length === 1) return open(found[0]);
    picker = {
      title: `${found.length} files match ${name}`,
      items: found.map((c) => ({
        label: c.path.split('/').pop() ?? c.path,
        description: c.path.split('/').slice(0, -1).join('/'),
        detail: c.inside ? undefined : 'outside your folders',
      })),
      places: [],
      onPick: (i) => void open(found[i]),
    };
  }

  // ---------------------------------------------------------------------------
  // Code navigation: definitions, references, go to line (see $lib/codeNav)
  // ---------------------------------------------------------------------------
  /** Code the symbol service reads: names link to definitions, and so on. */
  const isCode = $derived(!!shownPath && !forcePreview && hasSymbols(shownPath, editContent.slice(0, 200)));
  /** Above this the index's copy of the file is used instead of sending the buffer. */
  const LIVE_TEXT_MAX = 2 * 1024 * 1024;
  const liveText = () => (editContent.length <= LIVE_TEXT_MAX ? editContent : undefined);

  /** Several places to choose from, over the editor. */
  let picker = $state<{
    title?: string; items: PickItem[]; places: Place[]; filter?: boolean; placeholder?: string;
    /** Instead of jumping to `places[i]`. */
    onPick?: (i: number) => void;
  } | null>(null);
  /** A passing message over the editor ("No definition found"). */
  let notice = $state<string | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function flash(message: string) {
    notice = message;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = null), 2500);
  }

  /** "Greeter · pkg/greet.py" — the folder part relative to the file's own. */
  function describe(d: Definition): string {
    const here = shownPath?.split('/').slice(0, -1) ?? [];
    const parts = d.path.split('/');
    let i = 0;
    while (i < here.length && i < parts.length - 1 && here[i] === parts[i]) i++;
    const rel = d.path === shownPath ? 'this file' : parts.slice(Math.max(i, parts.length - 3)).join('/');
    return d.container ? `${d.container} · ${rel}` : rel;
  }

  async function goToDefinition(word = codeEditor?.wordAtCursor() ?? null) {
    if (!word || !shownPath || !isCode) return;
    let defs: Definition[];
    try {
      defs = await findDefinitions(word.text, shownPath, liveText());
    } catch (e) {
      flash(`Couldn't look up “${word.text}”: ${e}`);
      return;
    }
    const elsewhere = defs.filter((d) => !(d.path === shownPath && d.line === word.line && d.col === word.col));
    // Already at its only definition: where is it used, then?
    if (defs.length && !elsewhere.length) return findReferences(word);
    if (!elsewhere.length) {
      const unindexed = await unindexedType(shownPath);
      return flash(unindexed
        ? `No definition of “${word.text}” in this file, and ${unindexed} aren't indexed (Settings › Files)`
        : `No definition found for “${word.text}”`);
    }
    const places = elsewhere.map((d) => ({ path: d.path, line: d.line, col: d.col, len: d.name.length }));
    if (places.length === 1) return codeNav.jump(places[0]);
    picker = {
      title: `${elsewhere.length} definitions of “${word.text}”`,
      items: elsewhere.map((d) => ({ label: d.name, kind: d.kind, description: describe(d), detail: `:${d.line}` })),
      places,
    };
  }

  /** Rename Symbol (F2): the name at the cursor, wherever it is used as code. */
  async function renameAt(word = codeEditor?.wordAtCursor() ?? null) {
    if (!isCode) return flash('Rename works on names in code files');
    if (!word || !shownPath) return flash('Put the cursor on a name to rename it');
    if (readOnly) return flash('This document is read-only');
    await renameSymbol(word.text, shownPath, editContent);
  }

  function findReferences(word = codeEditor?.wordAtCursor() ?? null) {
    if (!word || !shownPath || !isCode) return;
    void codeNav.showReferences(word.text, shownPath, liveText());
  }

  /** A path in a stack trace or compiler message, ⌘-clicked: open it at its line. */
  async function openTraceLink(link: TraceLink) {
    let found: PathCandidate[];
    try {
      found = await resolvePathHint(link.hint, shownPath);
    } catch (e) {
      return flash(`Couldn't look up ${link.hint}: ${e}`);
    }
    if (!found.length) return flash(`Couldn't find ${link.hint}`);
    const open = async (c: PathCandidate) => {
      if (!c.inside && !(await confirmOutsideFile(c.path).catch(() => false))) return;
      codeNav.jump({ path: c.path, line: link.line, col: link.col ? link.col - 1 : 0 });
    };
    if (found.length === 1) return open(found[0]);
    picker = {
      title: `${found.length} files match ${link.hint}`,
      items: found.map((c) => ({
        label: c.path.split('/').pop() ?? c.path,
        description: c.path.split('/').slice(0, -1).join('/'),
        detail: c.inside ? `:${link.line}` : 'outside your folders',
      })),
      places: [],
      onPick: (i) => void open(found[i]),
    };
  }

  // Tools › Run Selection in Terminal (⌃⌘↩): the selection, or the line at the cursor.
  function runLabel(): string {
    const sel = codeEditor?.selection();
    return sel && sel.text.trim() ? 'Run Selection in Terminal' : 'Run Line in Terminal';
  }

  /** When the last run started: ⌃⌘↩ may reach both the page and the menu. */
  let lastRunAt = 0;

  /**
   * Tools › Run Selection in Terminal (⌃⌘↩, the right-click item). `taken`: the
   * text read when the right-click menu opened. By the time its item runs, the
   * click on the menu may have moved the cursor.
   */
  async function runSelectionInTerminal(taken?: string) {
    const now = Date.now();
    if (now - lastRunAt < 500) return;
    lastRunAt = now;
    const text = taken ?? textToRun(codeEditor?.selection() ?? null);
    if (!text) {
      await dialog.alert('Nothing to run', 'Select the commands to run, or put the cursor on a line that has one.');
      return;
    }
    await runText(text);
  }

  /**
   * Run `text` in the terminal of Settings › Run in, or at `place` (chosen from
   * Run In), asking first for more than one line. From ▶ it always asks: a document can put the
   * button under anything (`marked`).
   */
  async function runText(text: string, place?: RunPlace, marked = false) {
    const terminal = place ? 'app' : settings.runIn;
    const name = TERMINAL_NAMES[terminal] ?? 'Terminal';
    const lines = text.split('\n').length;
    if (marked || (lines > 1 && settings.runConfirmMultiline)) {
      const choice = await dialog.choose(`Run ${lines > 1 ? `${lines} lines` : 'this'} in ${name}?`, [
        { label: 'Run', value: 'run', primary: true },
        ...(marked ? [] : [{ label: 'Always Run', value: 'always' }]),
        { label: 'Cancel', value: 'cancel', cancel: true },
      ], inSight(text));
      if (choice === 'cancel') return;
      if (choice === 'always') toolHost.updateSettings?.({ runConfirmMultiline: false });
    }
    try {
      await runInTerminal({
        text,
        path: shownPath && !isUntitled(shownPath) ? shownPath : null,
        terminal,
        tab: settings.runInTab,
        start_in: settings.runStartIn,
        place: place ?? null,
      });
    } catch (e) {
      const why = String(e);
      await dialog.alert(`Couldn’t run it in ${name}`, why[0].toUpperCase() + why.slice(1));
    }
  }

  // ── Run In: a new tab here, one on a host, or an open one ─────────────────────
  /** Where text can run now. The hosts are read when they are asked for (they change). */
  interface Places {
    choices: RunChoice[];
    /** The hosts as the host list has them, in their folders. */
    tree: (choose: (alias: string) => void) => MenuEntry[];
  }
  const HERE: Places = { choices: runChoices([], []), tree: () => [] };
  async function runPlaces(): Promise<Places> {
    const [{ hosts, hasTerminal }, { hostTree }] = await Promise.all([import('$sessions/hosts.svelte'), import('$sessions/openMenu')]);
    if (!sessions.ui || !hosts.loaded) await hosts.load();
    const some = hosts.list.hosts.filter((h) => hasTerminal(h.kind));
    const folders = hosts.list.folders ?? [];
    return { choices: runChoices(some, sessions.ui?.openTabs() ?? []), tree: (choose) => hostTree(some, folders, (h) => choose(h.alias)) };
  }

  /** The right-click menu's Run In ▸. */
  function runSubmenu({ choices, tree }: Places, text: string): MenuEntry[] {
    const run = (place: RunPlace) => void runText(text, place);
    return runMenu(choices, tree((host) => run({ tab: 'new', host })), run);
  }

  /** Tools › Run In…: pick where, then run the selection or line. */
  async function runWherePicked() {
    const text = textToRun(codeEditor?.selection() ?? null);
    if (!text) {
      await dialog.alert('Nothing to run', 'Select the commands to run, or put the cursor on a line that has one.');
      return;
    }
    const { choices } = await runPlaces().catch(() => HERE);
    picker = {
      title: 'Run In',
      items: choices.map((c) => ({ label: c.label, description: c.description })),
      places: [],
      filter: true,
      placeholder: 'Where to run it (Kairo asks first for a host or an open tab)',
      onPick: (i) => void runText(text, choices[i].place),
    };
  }

  async function openContextMenu(at: { x: number; y: number }, word: Word | null, link: TraceLink | null = null) {
    const name = word?.text ?? '';
    const short = name.length > 24 ? name.slice(0, 23) + '…' : name;
    const line = word?.line ?? codeEditor?.cursor()?.line ?? 1;
    // Read now, not when the item runs (see runSelectionInTerminal).
    const toRun = textToRun(codeEditor?.selection() ?? null);
    const clip = codeEditor?.clipSelection() ?? null;
    // The hosts and open tabs, now (they change); a menu that waits shows late. A right-click
    // also reaches the window while another app is in front: bring it forward, or the system's
    // Paste (and the keys typed after any item) would go to that other app.
    const [places] = await Promise.all([
      Promise.race([runPlaces(), new Promise<null>((r) => setTimeout(() => r(null), 700))]).catch(() => null),
      document.hasFocus() ? null : getCurrentWindow().setFocus().catch(() => {}),
    ]);
    const entries: MenuEntry[] = [];
    if (link) {
      const where = `${link.hint.split('/').pop()}:${link.line}`;
      entries.push({ label: `Open ${where}`, action: () => openTraceLink(link) }, 'separator');
    }
    // Cut, Copy, Paste first: what a right-click on text is most often for (OCU-54).
    entries.push(...editEntries(clip, !!readOnly, {
      copy: (c) => void writeText(c.text).catch((err) => flash(`Couldn't copy: ${errorMessage(err)}`)),
      cut: (c) => void writeText(c.text)
        .then(() => { codeEditor?.deleteClip(c); })
        .catch((err) => flash(`Couldn't cut: ${errorMessage(err)}`)),
      selectAll: () => codeEditor?.selectAll(),
    }), 'separator');
    if (isCode) {
      entries.push(
        { label: 'Go to Definition', accelerator: keysOf('definition'), enabled: !!word, action: () => goToDefinition(word) },
        { label: 'Find All References', accelerator: keysOf('references'), enabled: !!word, action: () => findReferences(word) },
        { label: 'Rename Symbol…', accelerator: keysOf('rename'), enabled: !!word && !readOnly, action: () => void renameAt(word) },
        'separator',
      );
    }
    entries.push(
      { label: name ? `Highlight “${short}”` : 'Highlight', enabled: !!name && settings.onTheFlyHighlight,
        action: () => togglePinnedHighlight(name) },
      { label: name ? `Search Files for “${short}”` : 'Search Files', enabled: !!name,
        action: () => codeNav.searchWorkspace?.(name) },
      { label: 'Copy Reference', enabled: !isUntitled(shownPath), action: () => {
        if (shownPath) writeText(`${shownPath}:${line}`).catch(() => {});
      } },
      ...(isTable ? [{ label: 'Show Row in Table', action: () => showRowInTable(line) }] : []),
      'separator',
      ...addMenus(),
      'separator',
      ...(toolbox?.contextEntries() ?? []),
      { label: runLabel(), accelerator: keysOf('runInTerminal'), enabled: !!toRun,
        action: () => void runSelectionInTerminal(toRun) },
      { label: 'Run In', enabled: !!toRun, submenu: runSubmenu(places ?? HERE, toRun) },
      'separator',
      ...(followable ? [{ label: following ? 'Stop Following' : 'Follow (tail -f)', action: () => void toggleFollow() }] : []),
    );
    void showContextMenu(entries, at);
  }

  async function saveTableRows(csv: string) {
    try { await saveTauriFileAs(exportPath(isCsv ? ext : 'csv', '-rows'), csv); }
    catch (err) { flash(`Couldn't save the rows: ${errorMessage(err)}`); }
  }

  // ── From a table to its text and back (OCU-67) ─────────────────────────────
  /** Show a line of the file in its text: the tab open on it, else a new one beside. */
  function goToTextLine(line: number) {
    const path = shownPath;
    if (!path) return;
    // One in view before one behind another tab.
    const open = layout.panes.flatMap((p) => p.tabs
      .filter((t) => t.path === path && t.mode === 'source')
      .map((t) => ({ pane: p.id, tab: t.id, inView: t.id === p.activeTabId })));
    const at = open.find((o) => o.inView) ?? open[0];
    if (at) layout.selectTab(at.pane, at.tab);
    else layout.openBeside(path);
    revealLine.request(path, line);
  }
  /** Show the row a line of the text belongs to, in the table beside. */
  function showRowInTable(line: number) {
    const path = shownPath;
    if (!path) return;
    layout.openPreview(path);
    for (const p of layout.panes) {
      const t = p.tabs.find((x) => x.path === path && x.mode === 'preview');
      if (t) { layout.selectTab(p.id, t.id); break; }
    }
    revealLine.request(path, line);
  }

  // ── Add Markdown / Mermaid / PlantUML (OCU-27; lib/components/catalog) ──────
  // A Markdown document offers all three (diagrams in a fence of their language); a Mermaid or
  // PlantUML file its own, bare. On a read-only tab an item copies the component instead.

  /** The kinds this document can take, and whether diagrams go in a fence. */
  function addKinds(): ComponentKind[] {
    if (!shownPath || forcePreview) return [];
    if (isMarkdown) return ['markdown', 'mermaid', 'plantuml'];
    if (isMermaid) return ['mermaid'];
    if (isPuml) return ['plantuml'];
    return [];
  }

  const KIND_MENU: Record<ComponentKind, { label: string; list: readonly Component[] }> = {
    markdown: { label: 'Add Markdown', list: MARKDOWN },
    mermaid: { label: 'Add Mermaid Diagram', list: MERMAID },
    plantuml: { label: 'Add PlantUML Diagram', list: PLANTUML },
  };

  /** The components of a kind this document offers (deck items only in a Marp deck). */
  function offered(kind: ComponentKind): Component[] {
    const deck = kind === 'markdown' && isMarpDocument(editContent);
    return KIND_MENU[kind].list.filter((c) => !c.decksOnly || deck);
  }

  const itemLabel = (c: Component) => `${c.label}${c.beta ? ' (beta)' : ''}`;

  function addMenus(): MenuEntry[] {
    return addKinds().map((kind) => {
      const items = offered(kind);
      const entries: MenuEntry[] = [];
      let group = -1;
      for (const c of items.filter((i) => !i.more)) {
        if (group !== -1 && c.group !== group) entries.push('separator');
        group = c.group;
        entries.push({ label: itemLabel(c), action: () => void addComponent(c, kind) });
      }
      const more = items.filter((i) => i.more);
      if (more.length) {
        const sub: MenuEntry[] = [];
        let wasBeta = false;
        for (const c of more) {
          if (c.beta && !wasBeta && sub.length) sub.push('separator');
          wasBeta = !!c.beta;
          sub.push({ label: itemLabel(c), action: () => void addComponent(c, kind) });
        }
        entries.push('separator', { label: 'More', submenu: sub });
      }
      return { label: KIND_MENU[kind].label, submenu: entries };
    });
  }

  /** The components as commands (⌘K ">"), for this document. */
  function componentTools() {
    const engine: Record<ComponentKind, string> = { markdown: 'Markdown', mermaid: 'Mermaid', plantuml: 'PlantUML' };
    return addKinds().flatMap((kind) =>
      offered(kind).map((c) => ({
        label: `Add ${itemLabel(c)}`,
        description: `${engine[kind]}${c.more ? ' · More' : ''}`,
        detail: readOnly ? 'copies it' : 'at the cursor',
        run: () => void addComponent(c, kind),
      })),
    );
  }

  /** Insert a component at the cursor (or around the selection, where it means something). */
  async function addComponent(c: Component, kind: ComponentKind) {
    let template = c.template;
    if (c.picksImage) {
      const dir = shownPath && !isUntitled(shownPath) ? shownPath.slice(0, shownPath.lastIndexOf('/')) : '';
      const picked = await pickImage(dir || undefined).catch((e) => { flash(`Couldn't pick an image: ${errorMessage(e)}`); return null; });
      if (!picked) return;
      template = imageTemplate(dir, picked);
    }
    const diagramInMarkdown = kind !== 'markdown' && isMarkdown;
    if (diagramInMarkdown) template = fenced(kind, template);
    if (readOnly || !codeEditor) {
      await writeText(plainText(template)).catch(() => {});
      flash(`Copied: ${c.label}`);
      return;
    }
    const selected = codeEditor.selection()?.text ?? '';
    if (selected && c.wrap && !diagramInMarkdown) template = c.wrap(selected);
    codeEditor.insertSnippet(template, {
      block: c.block || diagramInMarkdown || kind !== 'markdown',
      blankLines: isMarkdown,
      replaceSelection: !!(selected && c.wrap),
    });
  }

  // Symbols: the outline beside a code file, and ⇧⌘O.
  let showSymbols = $state(false);
  let codeSymbols = $state.raw<CodeSymbol[]>([]);
  let symbolsSeq = 0;
  let cursorLine = $state(1);

  // While the outline shows, it follows the text — after a pause in typing.
  $effect(() => {
    if (!showSymbols || !isCode || !shownPath) return;
    const path = shownPath;
    const text = editContent;
    const seq = ++symbolsSeq;
    const id = setTimeout(async () => {
      const list = await fileSymbols(path, text).catch(() => [] as CodeSymbol[]);
      if (seq === symbolsSeq) codeSymbols = list;
    }, text.length > 512 * 1024 ? 1200 : 300);
    return () => clearTimeout(id);
  });

  const symbolItems = $derived(
    codeSymbols.map((s, i) => ({ id: String(i), level: s.depth + 1, text: s.name, kind: s.kind }))
  );
  /** The innermost symbol around the cursor (symbols come outer before inner). */
  const currentSymbolId = $derived.by(() => {
    let best = -1;
    codeSymbols.forEach((s, i) => { if (s.startLine <= cursorLine && cursorLine <= s.endLine) best = i; });
    return best >= 0 ? String(best) : null;
  });

  const symbolPlace = (path: string, s: CodeSymbol): Place =>
    ({ path, line: s.line, col: s.col, len: s.kind === 'impl' ? 0 : s.name.length });

  function selectSymbol(id: string) {
    const sym = codeSymbols[Number(id)];
    if (sym && shownPath) codeNav.jump(symbolPlace(shownPath, sym));
  }

  /** The open file's symbols, for the search field's "@" list. */
  async function symbolEntries(): Promise<FileSymbolEntry[]> {
    if (!shownPath || forcePreview || !isCode) return [];
    const path = shownPath;
    const list = await fileSymbols(path, editContent).catch(() => [] as CodeSymbol[]);
    return list.map((sym) => ({
      name: sym.name,
      kind: sym.kind,
      container: sym.container ?? '',
      line: sym.line,
      place: symbolPlace(path, sym),
    }));
  }

  // The source editor of the active pane serves the Go menu and its shortcuts.
  $effect(() => {
    if (!active || forcePreview || !shownPath || isDocPreview || isDiagramPreview) return;
    const path = shownPath;
    const api = {
      place: (): Place | null => {
        const c = codeEditor?.cursor();
        return c ? { path, line: c.line, col: c.col } : null;
      },
      run: (action: EditorAction) => {
        if (action === 'definition') void goToDefinition();
        else if (action === 'references') findReferences();
        else if (action === 'goToLine') omnibox.open(':');
        else if (action === 'bracket') codeEditor?.matchingBracket();
        else if (action === 'symbolsInFile') omnibox.open('@');
        else if (action === 'find') openFind(false);
        else if (action === 'findReplace') openFind(true);
        else if (action === 'rename') void renameAt();
        else if (action === 'inspect') toolbox?.inspect();
        else if (action === 'tools') omnibox.open('>');
        else if (action === 'generate') toolbox?.openGenerator();
        else if (action === 'insertUuid') toolbox?.insertQuick('uuid4');
        else if (action === 'insertNow') toolbox?.insertQuick('nowIso');
        else if (action === 'toggleInvisibles') toolbox?.toggleInvisibles();
        else if (action === 'regexChecker') toolbox?.openRegexChecker();
        else if (action === 'runInTerminal') void runSelectionInTerminal();
        else if (action === 'runWhere') void runWherePicked();
      },
      lineCount: () => codeEditor?.lineCount() ?? 0,
      symbols: symbolEntries,
      tools: () => [...(toolbox?.paletteEntries() ?? []), ...componentTools()],
      focus: () => codeEditor?.focus(),
    };
    codeNav.active = api;
    return () => { if (codeNav.active === api) codeNav.active = null; };
  });

  // ⌃⌘↩ in the editor. The menu item carries the same key, but on macOS the key
  // never reached it from the page. Capture phase, before the editor's own keys.
  function handleKeydownCapture(e: KeyboardEvent) {
    if (OS !== 'mac' || shortcut(e, OS, 'panel', 'editor') !== 'runInTerminal') return;
    if (!codeEditor || forcePreview || !(e.target as Element | null)?.closest?.('.cm-editor')) return;
    e.preventDefault();
    e.stopPropagation();
    void runSelectionInTerminal();
  }

  // Keyboard shortcuts scoped to the panel
  function handleKeydown(e: KeyboardEvent) {
    // Taken by the editor already (⌥⌘0 folds all; it isn't also "reset zoom").
    if (e.defaultPrevented) return;
    const id = shortcut(e, OS, 'panel');
    const act: (() => void) | undefined =
      id === 'zoomIn' ? () => adjustZoom(1)
      : id === 'zoomOut' ? () => adjustZoom(-1)
      : id === 'zoomReset' ? resetZoom
      : id === 'saveAs' ? () => void saveAs()
      : id === 'save' ? () => void saveFile()
      : id === 'tools' && !forcePreview ? () => toolbox?.openPalette()
      : id === 'inspect' && !forcePreview ? () => toolbox?.inspect()
      : id === 'findReplace' ? () => openFind(true)
      : id === 'find' ? () => openFind(false)
      : undefined;
    if (act) {
      e.preventDefault();
      // With a document open ⌘F is its own: the header's field must not take it as well.
      e.stopPropagation();
      act();
      return;
    }
    if (e.key === 'Escape' && showDocSearch) closeFind();
    if (e.key === 'Enter' && docQuery)  { e.shiftKey ? prevMatch() : nextMatch(); }
    // NB: Option+Space is deliberately NOT handled here — see handleWindowKeydown.
    // Keydown from the editor bubbles through <main> up to window, so running the
    // toggle in both places pinned the term and then immediately unpinned it.
  }

  // Option+Space must be caught at window level — the <main> element
  // is not always focused so panel-scoped keydown misses it.
  function handleWindowKeydown(e: KeyboardEvent) {
    // Only the active pane's panel responds to these window-level shortcuts,
    // otherwise every mounted panel would answer at once.
    if (!active) return;

    // ← / → step through the pages of a multi-page diagram preview. Skipped
    // while typing, so the find field's own cursor keys still work.
    if (isDiagramPreview && isPuml && pumlPages.length > 1 &&
        (e.key === 'ArrowLeft' || e.key === 'ArrowRight') &&
        !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      const t = e.target as HTMLElement | null;
      const typing = !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable);
      if (!typing) {
        e.preventDefault();
        if (e.key === 'ArrowLeft') prevPumlPage(); else nextPumlPage();
        return;
      }
    }

    if (shortcut(e, OS, 'panel') === 'pinHighlight') {
      if (!settings.onTheFlyHighlight) return;
      e.preventDefault();
      togglePinnedHighlight();
    }
  }

  // ---------------------------------------------------------------------------
  // Pinned selection highlights (Option+Space)
  // ---------------------------------------------------------------------------
  // Full 32-color palette used in order for successive pinned terms
  const PINNED_COLORS = PALETTE.map(c => c.hex);

  // exact text → PINNED_COLORS index
  let pinnedHighlights = $state(new Map<string, number>());
  let nextColorSlot    = $state(0);

  /** The selected text: in the editor, else in a rendered preview. */
  function selectedText(): string {
    const s = codeEditor?.selectedText();
    if (s) return s;
    const inFrame = (mdViewEl ?? diagramViewEl)?.ownerDocument.getSelection()?.toString().trim();
    return inFrame || (window.getSelection()?.toString().trim() ?? '');
  }

  function togglePinnedHighlight(text = selectedText()) {
    const sel = text;
    if (!sel) return;
    const next = new Map(pinnedHighlights);
    if (next.has(sel)) {
      // already pinned → remove
      next.delete(sel);
    } else {
      // new term → assign next color slot
      next.set(sel, nextColorSlot % PINNED_COLORS.length);
      nextColorSlot = nextColorSlot + 1;
    }
    pinnedHighlights = next;
  }

  function hexToRgba(hex: string, alpha: number): string {
    const h = hex.replace('#', '');
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  // ---------------------------------------------------------------------------
  // Marking text inside rendered HTML — see $lib/textMark for the offset work.
  // ---------------------------------------------------------------------------
  function applyPinnedPass(html: string, re: RegExp, bg: string): string {
    const charMap = buildCharMap(html);
    if (!charMap.length) return html;
    const plain = decodeFromMap(html, charMap);

    const open = `<mark style="background:${bg};border-radius:2px;padding:0 1px">`;
    const ranges: Array<Range & { open: string }> = [];
    re.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = re.exec(plain)) !== null) {
      if (m[0].length) ranges.push({ start: m.index, end: m.index + m[0].length, open });
      else re.lastIndex++;
    }
    return wrapRanges(html, charMap, ranges);
  }

  function injectPinnedHighlights(html: string): string {
    if (!pinnedHighlights.size || !settings.onTheFlyHighlight) return html;
    let result = html;
    for (const [text, ci] of pinnedHighlights) {
      const re = new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'g');
      const bg = hexToRgba(PINNED_COLORS[ci], 0.85);
      result = applyPinnedPass(result, re, bg);
    }
    return result;
  }

  /** The most the highlight rules colour in a rendered note: each is a node, and the note may be anybody's. */
  const MAX_MARKS = 20_000;

  /** The highlight rules' colours in a rendered note. */
  function injectRules(html: string, ranges: RuleRange[]): string {
    if (!ranges.length) return html;
    return wrapRanges(html, buildCharMap(html), ranges.map((r) => ({ start: r.start, end: r.end, open: `<mark style="background:none;color:${r.color}">` })));
  }

  const FIND_MARK     = '<mark class="find-hit">';
  const FIND_MARK_CUR = '<mark class="find-hit current">';

  /**
   * Rendered markdown with the pinned highlights and the search hits marked in.
   *
   * Hit offsets are found against the pieces' text, and the pinned pass only ever
   * inserts *tags* — which buildCharMap skips — so the offsets stay valid
   * against the marked-up html and the two passes compose.
   */
  const keptMarked = new Kept();
  const keptRanges = new Kept<RuleRange[]>();
  const previewPieces = $derived.by(() => {
    const r = renderer;
    if (!safePieces.length || !r) return [];
    const hits = byPiece(docHits.length ? docTexts.map((t) => t.length) : [], docHits.map((h, i) => ({
      start: h.start, end: h.end, open: i === currentMatchIdx ? FIND_MARK_CUR : FIND_MARK,
    })));
    const pins = settings.onTheFlyHighlight ? JSON.stringify([...pinnedHighlights]) : '';
    const rules = previewRules.length ? JSON.stringify(previewRules.map((r) => [r.re.source, r.color])) : '';
    let marks = 0;
    const out = safePieces.map((safe, i) => {
      const here = hits[i] ?? [];
      // A piece past the most has no colours; the one that reaches it has at most as many again.
      const ranges = !rules || marks >= MAX_MARKS ? [] : keptRanges.get(`${rules}\n${safe}`, () => ruleRangesByLine(decodeFromMap(safe, buildCharMap(safe)), previewRules, MAX_MARKS));
      marks += ranges.length;
      const marked = !here.length && pins.length < 3 && !ranges.length ? safe : keptMarked.get(`${ranges.length ? rules : ''}\n${pins}\n${JSON.stringify(here)}\n${safe}`, () => {
        let html = injectPinnedHighlights(injectRules(safe, ranges));
        if (here.length) html = wrapRanges(html, buildCharMap(html), here);
        // The marks are spliced in as text, which assumes no `>` inside an
        // attribute value; sanitizing again guarantees a splice can't go live.
        return html === safe ? safe : r.sanitizeHtml(html);
      });
      // Local images last: their blob: URLs are the app's own, and the sanitizer
      // (which allows no blob: links) would strip them.
      return rewriteLocalImages(marked, filePath, localImages.get);
    });
    keptMarked.turn();
    keptRanges.turn();
    return out;
  });
  /** Counts the times the view got new nodes: what works on them runs again. */
  let shownParts = $state(0);
  /** All of them are in. */
  let shownWhole = $state(false);

  // ▶ on the preview's shell code blocks (see $lib/runBlocks). What each runs
  // comes from the Markdown source; the buttons go on after every change.
  const runnable = $derived(isDocPreview && !isMarp ? prepared.shell : []);

  $effect(() => {
    void shownParts;
    const blocks = runnable;
    const el = mdViewEl;
    if (!el || !blocks.length) return;
    const title = `Run in ${TERMINAL_NAMES[settings.runIn] ?? 'Terminal'}`;
    let cancelled = false;
    tick().then(() => {
      if (!cancelled) addRunButtons(el, blocks, title, (text) => void runText(text, undefined, true));
    });
    return () => { cancelled = true; };
  });

  // Fetch the local images the document shows (see $lib/localImages).
  $effect(() => {
    for (const piece of safePieces) for (const p of localImageRefs(piece, filePath)) localImages.load(p);
  });

  // ---------------------------------------------------------------------------
  // Marp deck view — a shadow root, so the deck's theme and <style> rules can't
  // reach the app (and the app's prose styles don't reach the slides).
  // ---------------------------------------------------------------------------
  let marpHostEl = $state.raw<HTMLElement | undefined>();
  $effect(() => {
    const view = mdViewEl;
    if (!view || !isMarp) { marpHostEl = undefined; return; }
    const host = view.ownerDocument.createElement('div');
    host.className = 'marp-host';
    view.replaceChildren(host);
    marpHostEl = host;
  });
  let marpRoot = $state.raw<ShadowRoot | null>(null);
  /** WebKit's slide-scaling fix, re-applied after each render (see $lib/marp). */
  let slideFix: import('$lib/marp').SlideFix | null = null;

  $effect(() => {
    const host = marpHostEl;
    const mod = marpMod;
    if (!host || !mod) { marpRoot = null; return; }
    const root = host.shadowRoot ?? host.attachShadow({ mode: 'open' });
    root.replaceChildren(host.ownerDocument.createElement('style'), host.ownerDocument.createElement('div'));
    marpRoot = root;
    slideFix = mod.fixSlides(root);
    return () => { slideFix?.stop(); slideFix = null; marpRoot = null; };
  });

  // The CSS goes in as text, never as markup: it comes from the document.
  $effect(() => {
    const root = marpRoot;
    if (!root || !marpMod) return;
    const style = root.firstChild as HTMLStyleElement;
    const css = marpMod.MARP_FRAME_CSS + '\n' + (marpOut?.css ?? '');
    if (style.textContent !== css) style.textContent = css;
  });

  $effect(() => {
    const root = marpRoot;
    if (!root) return;
    (root.lastChild as HTMLElement).innerHTML = previewPieces.join('');
    if (marpMod && marpOut) marpMod.showNotes(root, marpOut.notes);
    slideFix?.refresh();
  });

  /** Where the rendered document's nodes live: the deck's shadow root, or the view. */
  function docRoot(): ParentNode | undefined {
    return isMarp ? (marpRoot ?? undefined) : mdViewEl;
  }

  // ---------------------------------------------------------------------------
  // Custom highlight rules — compiled once per settings/file change
  // ---------------------------------------------------------------------------
  const activeRules = $derived.by((): ColorRule[] => {
    return rulesFor(settings, fileName).flatMap(r => {
      try { return [{ re: new RegExp(r.regex, 'gi'), color: r.color }]; } catch { return []; }
    });
  });

  /** Those of a rendered note, when the settings ask for them there. */
  const previewRules = $derived(settings.rulesInPreview ? activeRules : []);

  // What the CodeMirror editor paints over the text (see $lib/editor/decorations).
  let codeEditor = $state<ReturnType<typeof CodeEditor> | undefined>();
  let toolbox = $state<ReturnType<typeof Toolbox> | undefined>();

  // Value hints: off, in log files, or everywhere (Settings › Tools, or the editor's menu).
  const hintsOn = $derived(
    settings.valueHints === 'everywhere'
      || (settings.valueHints === 'logs' && !!shownPath && !isUntitled(shownPath) && fileKinds.of(shownPath) === 'log'),
  );
  const hintsExt = $derived(hintsOn ? valueHintsExt(() => toolbox?.ctx() ?? defaultCtx()) : null);
  // Invisible characters: line endings come from the document's own text (CodeMirror keeps no \r).
  const invisExt = $derived(settings.showInvisibles ? invisiblesExt(() => editContent) : null);
  let cmScrollEl = $state<HTMLElement | undefined>();

  // ── Follow a growing file, like tail -f (OCU-32; documents.follow) ──────
  // Only when the user asks (the header button on a log, or the right-click menu on any file).
  // The document is read-only meanwhile. This view sticks to the end until the user scrolls up;
  // then a pill counts the lines added since, and brings them into view.
  const following = $derived(!!doc?.follow);
  const followable = $derived(
    !forcePreview && !!shownPath && !isUntitled(shownPath) && doc?.status === 'ready' && doc.readOnly !== 'error',
  );
  const isLogFile = $derived(!!shownPath && !isUntitled(shownPath) && fileKinds.of(shownPath) === 'log');
  let followStick = $state(true);
  /** The lines followed when this view stopped sticking: the pill counts the rest. */
  let followSeen = $state(0);
  const followNew = $derived(following && !followStick ? Math.max(0, (doc?.follow?.lines ?? 0) - followSeen) : 0);

  async function toggleFollow() {
    const path = shownPath;
    if (!path) return;
    if (documents.isFollowing(path)) {
      documents.unfollow(path);
      return;
    }
    if (documents.isDirty(path)) {
      flash('Save or revert your edits first: a followed file is read-only.');
      return;
    }
    if (await documents.follow(path)) {
      followStick = true;
      await tick();
      codeEditor?.scrollToEnd();
    } else {
      flash('This file can’t be followed.');
    }
  }

  /** The pill: back to the end, following again. */
  function followToEnd() {
    followStick = true;
    codeEditor?.scrollToEnd();
  }

  // Text added (or the file read again): a view at the end stays there.
  $effect(() => {
    const f = doc?.follow;
    if (!f) return;
    void f.lines; void f.resets; void doc?.text.length;
    untrack(() => {
      if (followStick) void tick().then(() => codeEditor?.scrollToEnd());
    });
  });

  // A view at the end has shown every line: the title bar's chip counts only lines no view has
  // shown (OCU-50).
  $effect(() => {
    const f = doc?.follow;
    const path = shownPath;
    if (!f || !path || !followStick) return;
    void f.lines;
    untrack(() => documents.followSeen(path));
  });

  // The chip's menu asks for the end of a followed document: a view showing it goes there. A
  // view that has just switched to it only notes where the count is.
  let followJumpSeen = { path: '', jump: 0 };
  $effect(() => {
    const path = shownPath ?? '';
    const jump = doc?.follow?.jump ?? 0;
    untrack(() => {
      if (path === followJumpSeen.path && jump > followJumpSeen.jump && following) void tick().then(followToEnd);
      followJumpSeen = { path, jump };
    });
  });

  // Each view starts sticking when its document starts following (another tab may start it).
  $effect(() => {
    if (following) untrack(() => { followStick = true; });
  });

  // Scrolling away from the end stops sticking; scrolling back to it sticks again.
  $effect(() => {
    const el = cmScrollEl;
    if (!el) return;
    const onScroll = () => {
      if (!documents.isFollowing(shownPath)) return;
      const atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - 2 * rowH;
      if (atEnd && !followStick) followStick = true;
      else if (!atEnd && followStick) {
        followStick = false;
        followSeen = doc?.follow?.lines ?? 0;
      }
    };
    el.addEventListener('scroll', onScroll, { passive: true });
    return () => el.removeEventListener('scroll', onScroll);
  });
  const cmDeco = $derived<DecoConfig>({
    rules: activeRules,
    pinned: settings.onTheFlyHighlight
      ? [...pinnedHighlights].map(([text, ci]) => ({ text, background: hexToRgba(PINNED_COLORS[ci], 0.85) }))
      : [],
    indentRainbow: settings.indentRainbow,
    csv: csvDelimiter,
    matcher: hasTerms ? activeMatcher : null,
    current: totalMatches > 0 ? currentMatchIdx : -1,
    errorLine: jsonErrorLine,
  });

</script>

<svelte:window onkeydown={handleWindowKeydown} />
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<main class="main-panel" class:toolbar-bottom={settings.toolbarPosition === 'bottom'} onkeydown={handleKeydown} onkeydowncapture={handleKeydownCapture} tabindex="-1">
  {#if !filePath}
    <div class="placeholder tk-empty">
      <Search size={32} strokeWidth={1.5} />
      <p>Select a file to preview it here.</p>
      <button class="tk-btn" onclick={() => sessions.newTerminal()}>New Terminal</button>
    </div>

  {:else if isLoading}
    <div class="placeholder tk-empty"><p>Loading…</p></div>

  {:else}
    <!-- header + find-bar wrapper (order flips with toolbar-bottom) -->
    <div class="toolbar-wrap">
      <!-- header -->
      <div class="panel-header" bind:clientWidth={headerW}>
      <!-- Breadcrumb (left) -->
      <div class="breadcrumb" title={filePath ?? ''}>
        <!-- Folders give way from the left ("… / logs /"); the file name stays whole.
             rtl puts the ellipsis on the left; the bdi keeps the path reading ltr. -->
        <span class="crumb-dirs" dir="rtl"><bdi>
          {#each (filePath?.split('/').slice(0, -1) ?? []) as part}
            {#if part}<span class="crumb">{part}</span><span class="sep">/</span>{/if}
          {/each}
        </bdi></span>
        <span class="crumb-file">{fileName}</span>
        {#if canLabel(filePath)}
          <button
            class="labels"
            class:none={!ownLabels.length}
            class:narrow={headerW < 520}
            onclick={chooseLabels}
            aria-haspopup="menu"
            aria-label={labelWords(ownLabels) || 'Add a label'}
            title={ownLabels.length ? `${labelWords(ownLabels)}. Click to change them` : 'Add a label'}
          >
            {#each ownLabels as l (l.id)}
              <span class="label-chip" style:--label={l.colour}><span class="label-dot"></span><span class="label-name">{l.name}</span></span>
            {:else}<Tag size={13} />{/each}
          </button>
        {/if}
      </div>

      <!-- Secondary toolbar (right). Folds behind ⋯ when it would take more
           than 20% of the header; stays open while the pointer is over it. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="tools-zone" onmouseleave={() => (tempExpanded = false)}>
        <!-- Only while actually collapsed: once expanded the buttons speak for
             themselves, and it re-collapses as soon as the pointer leaves. -->
        {#if isCollapsed}
          <button class="tk-icon-btn tk-small" onclick={() => (tempExpanded = true)} title="More actions">
            <MoreHorizontal size={14} />
          </button>
        {/if}
        <div class="tools-clip" style={toolsClipStyle}>
      <div class="header-tools" bind:clientWidth={toolsW}>
        {#if zoomDelta !== 0}
          <button class="tk-icon-btn tk-small" onclick={resetZoom} title="Reset zoom (100%)">
            <ZoomOut size={14} />
          </button>
        {/if}

        <!-- Clear on-the-fly highlights (first when present). A diagram preview
             is one SVG — there is no text to pin, so nothing to clear. -->
        {#if pinnedHighlights.size > 0 && settings.onTheFlyHighlight && !isDiagramPreview}
          <button
            class="tk-icon-btn tk-small"
            onclick={() => { pinnedHighlights = new Map(); nextColorSlot = 0; }}
            title="Clear all on-the-fly highlights"
          >
            <Eraser size={14} />
          </button>
        {/if}

        <!-- Save / Save As belong to the editable buffer, which the source view
             and a CSV's table have; another preview offers an export of what it renders instead. -->
        {#if canSave && isEditedHere && !readOnly}
          <button class="tk-icon-btn tk-small" onclick={saveFile} title={withKey('Save', 'save')}>
            <Save size={14} />
          </button>
        {/if}

        {#if filePath && isEditedHere && !readOnly}
          <button class="tk-icon-btn tk-small" onclick={saveAs} title={withKey('Save As…', 'saveAs')}>
            <SaveAll size={14} />
          </button>
        {/if}

        {#if isDocPreview}
          <button class="tk-icon-btn tk-small" onclick={exportRenderedHtml} title="Export rendered HTML…">
            <Download size={14} />
          </button>
        {/if}

        {#if isDiagramPreview && previewSvg}
          <button class="tk-icon-btn tk-small" onclick={fitDiagramToWidth} title="Fit diagram to width">
            <Scan size={14} />
          </button>
          <button class="tk-icon-btn tk-small" class:ok={copiedSvg} onclick={copyDiagramSvg} title="Copy diagram SVG">
            {#if copiedSvg}<Check size={14} />{:else}<Copy size={14} />{/if}
          </button>
          <button class="tk-icon-btn tk-small" onclick={exportDiagramSvg} title="Export diagram SVG…">
            <Download size={14} />
          </button>
          <button class="tk-icon-btn tk-small" onclick={exportDiagramPng} title="Export diagram PNG…">
            <ImageDown size={14} />
          </button>
        {/if}

        <!-- Multi-page diagrams (PlantUML `newpage`): a document-level control,
             so it sits with the other document-level controls. -->
        {#if isDiagramPreview && isPuml && pumlPages.length > 1}
          <div class="pager-group">
            <button class="tk-icon-btn tk-small" onclick={prevPumlPage} disabled={pumlPage === 0} title="Previous page (←)">
              <ChevronLeft size={14} />
            </button>
            <span class="pager-count">{pumlPage + 1}/{pumlPages.length}</span>
            <button class="tk-icon-btn tk-small" onclick={nextPumlPage} disabled={pumlPage === pumlPages.length - 1} title="Next page (→)">
              <ChevronRight size={14} />
            </button>
          </div>
        {/if}

        <!-- The toolbox: the Tools palette, and the tools pinned in Settings › Tools. -->
        {#if !forcePreview && shownPath}
          {#each (settings.pinnedTools ?? []).map((id) => toolById(id)).filter((t) => !!t) as t (t!.id)}
            <button class="text-btn" onclick={() => toolbox?.runToolById(t!.id)} title="{t!.title} ({t!.group})">{t!.title}</button>
          {/each}
          <button class="tk-icon-btn tk-small" onclick={() => toolbox?.openPalette()} title="{withKey('Tools', 'tools')} · {keyLabel('inspect')}{isMac ? ' or ⌥⌘-click' : ' or Ctrl+Alt-click'} inspects a value">
            <Wrench size={14} />
          </button>
        {/if}

        <!-- JSON tools: on the text, not on its table, where a change would not be seen. -->
        {#if isJson && !forcePreview}
          <button
            class="tk-icon-btn tk-small"
            class:ok={jsonValidFlash}
            class:err={!!jsonError}
            onclick={validateJsonNow}
            title="Validate JSON"
          >
            {#if jsonError}<CircleAlert size={14} />{:else}<CircleCheck size={14} />{/if}
          </button>
          <button class="tk-icon-btn tk-small" onclick={formatJson} title="Toggle JSON formatting (pretty ↔ one line)">
            <Braces size={14} />
          </button>
        {/if}

        <!-- Diagrams in light or dark for this view (OCU-31): lit while it overrides the default. -->
        {#if showsDiagrams && tabId}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={diagramOverridden}
            onclick={chooseDiagramTheme}
            title="Diagrams: {diagramTheme === 'dark' ? 'dark' : 'light'}{diagramChoice === 'follow' ? ', following the notes' : ''}{diagramOverridden ? ' (this view only)' : ''}"
          >
            {#if diagramTheme === 'dark'}<Moon size={14} />{:else}<Sun size={14} />{/if}
          </button>
        {/if}

        <!-- Follow (OCU-32): on a log, or while following (any file: right-click › Follow). -->
        {#if followable && (isLogFile || following)}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={following}
            onclick={toggleFollow}
            title={following ? 'Stop following' : 'Follow: show lines as they are added (like tail -f)'}
          >
            <Logs size={14} />
          </button>
        {/if}

        <!-- In-document search toggle. Hidden over a diagram: an engine-generated
             SVG has no document text to search. -->
        {#if !isDiagramPreview}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={showDocSearch}
            onclick={() => { if (showDocSearch) closeFind(); else openFind(false); }}
            title={withKey('Find in file', 'find')}
          >
            <Search size={14} />
          </button>
        {/if}

        <!-- Open the preview beside the text, for every type that has one ($lib/preview).
             Hidden on a preview tab, which is already the rendered view. -->
        {#if rendered && !forcePreview}
          <button
            class="tk-icon-btn tk-small"
            onclick={() => onOpenPreview?.()}
            title="Open preview in another pane"
          >
            <Eye size={14} />
          </button>
        {/if}

        <!-- A table's columns, its rows by group or only the duplicates, and the selected row as a card. -->
        {#if isTablePreview}
          <button
            class="tk-icon-btn tk-small"
            onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); tableView?.columnsMenu({ x: r.left, y: r.bottom + 2 }); }}
            title="Columns: show, hide, keep in place"
          >
            <Columns3 size={14} />
          </button>
          <button
            class="tk-icon-btn tk-small"
            onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); tableView?.groupMenu({ x: r.left, y: r.bottom + 2 }); }}
            title="Group rows by a column, find duplicates"
          >
            <Sigma size={14} />
          </button>
          <button class="tk-icon-btn tk-small" onclick={() => tableView?.toggleCard()} title="Show the selected row as a card (Space)">
            <Rows3 size={14} />
          </button>
        {/if}

        <!-- Wrap text — a source-view concern; rendered prose already wraps. -->
        {#if !forcePreview}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={wrapText}
            onclick={() => (wrapText = !wrapText)}
            title={wrapText ? 'Disable text wrap' : 'Enable text wrap'}
          >
            <WrapText size={14} />
          </button>
        {/if}

        <!-- How wide a tab is, here only; lit while it is not the default. -->
        {#if !forcePreview && tabId}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={ownTabWidth}
            onclick={chooseTabWidth}
            aria-haspopup="menu"
            title="Tab width: {tabWidth}{ownTabWidth ? ' (this view only)' : ''}"
          >
            <TabWidth size={14} />
          </button>
        {/if}

        <!-- Its counterpart in a document preview: prose keeps a readable
             measure by default, or takes the full column. -->
        {#if isDocPreview}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={fullWidth}
            onclick={() => (fullWidth = !fullWidth)}
            title={fullWidth ? 'Use reading width' : 'Use full width'}
          >
            <StretchHorizontal size={14} />
          </button>
        {/if}

        <!-- A code file's symbols, beside the source. -->
        {#if isCode && !isDocPreview && !isDiagramPreview}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={showSymbols}
            onclick={() => (showSymbols = !showSymbols)}
            title={showSymbols ? 'Hide symbols' : 'Show symbols'}
          >
            <ListTree size={14} />
          </button>
        {/if}
        <!-- Navigation rail: minimap, outline or diagram map depending on view; a table has none. -->
        {#if !isTablePreview}
          <button
            class="tk-icon-btn tk-small"
            class:tk-on={showRail}
            onclick={() => (showRail = !showRail)}
            title={showRail ? `Hide ${railName}` : `Show ${railName}`}
          >
            {#if isDocPreview}
              <ListTree size={14} />
            {:else if isDiagramPreview}
              <MapIcon size={14} />
            {:else}
              <PanelRight size={14} />
            {/if}
          </button>
        {/if}

        <!-- Document info drawer toggle (last in the toolbar) -->
        <button
          class="tk-icon-btn tk-small"
          class:tk-on={infoOpen}
          onclick={() => (infoOpen = !infoOpen)}
          title={infoOpen ? 'Hide document info' : 'Show document info'}
        >
          <Info size={14} />
        </button>

      </div><!-- end .header-tools -->
        </div><!-- end .tools-clip -->
      </div><!-- end .tools-zone -->
    </div><!-- end .panel-header -->

    <!-- Find (and replace) in this document -->
    {#if showDocSearch}
      <FindBar
        bind:this={findBar}
        bind:query={docQuery}
        bind:replacement={replaceText}
        bind:showReplace
        total={totalMatches}
        current={currentMatchIdx}
        editable={findEditable}
        {inSelection}
        error={docQuery.trim() ? docMatcher.error : null}
        onPrev={prevMatch}
        onNext={nextMatch}
        onClose={closeFind}
        onToggleSelection={toggleInSelection}
        onSelectAll={selectAllMatches}
        onReplace={replaceCurrent}
        onReplaceAll={replaceAllMatches}
      />
    {/if}

    <!-- JSON validation error bar -->
    {#if jsonError}
      <div class="json-error-bar tk-banner tk-error" transition:heightMotion>
        <CircleAlert size={13} />
        <span class="tk-banner-text json-error-text">Line {jsonError.line}:{jsonError.col} — {jsonError.message}</span>
        <button class="tk-icon-btn tk-small" onclick={() => (jsonError = null)} title="Dismiss" aria-label="Dismiss"><X size={13} /></button>
      </div>
    {/if}

    <!-- Unsaved edits a backup brought back after Kairo closed without saving them: until the
         document is saved, reverted or closed (OCU-34) -->
    {#if isEditedHere && restored}
      <div class="notice-bar tk-banner restored-bar" transition:heightMotion>
        <ArchiveRestore size={13} />
        {#if isUntitled(shownPath)}
          <span class="tk-banner-text">{documents.untitled[shownPath!]?.note ?? 'Untitled'} · came back after Kairo closed without saving it</span>
          <button class="tk-btn" onclick={saveAs}>Save As…</button>
        {:else}
          <span class="tk-banner-text">Unsaved edits came back after Kairo closed without saving them</span>
          <button class="tk-btn" onclick={saveFile}>Save</button>
          {#if doc?.disk === 'same'}
            <button class="tk-btn" onclick={revertToSaved}>Revert</button>
          {/if}
        {/if}
      </div>
    <!-- An untitled document (a conversion's result): where it came from, and how to keep it -->
    {:else if isEditedHere && isUntitled(shownPath) && doc?.status === 'ready'}
      <div class="notice-bar tk-banner" transition:heightMotion>
        <FilePlus size={13} />
        <span class="tk-banner-text">{documents.untitled[shownPath!]?.note ?? 'Untitled'} · not saved yet</span>
        <button class="tk-btn" onclick={saveAs}>Save As…</button>
      </div>
    {/if}

    <!-- Following the file as it grows (OCU-32) -->
    {#if isEditedHere && following && doc?.follow}
      <div class="notice-bar tk-banner" transition:heightMotion>
        <Logs size={13} />
        <span class="tk-banner-text">
          {#if doc.follow.waiting}
            Following · the file is gone for now; waiting for it to come back
          {:else if doc.follow.start > 0}
            Following the last {humanSize(Math.max(0, doc.size - doc.follow.start))} of {humanSize(doc.size)} · read-only
          {:else}
            Following · lines appear as they are added · read-only
          {/if}
        </span>
        <button class="tk-btn" onclick={toggleFollow}>Stop</button>
      </div>
    {/if}

    <!-- Why the document can't be edited (an unreadable file shows its error as the text) -->
    {#if isEditedHere && (readOnly === 'truncated' || readOnly === 'lossy' || readOnly === 'handed')}
      <div class="notice-bar tk-banner" transition:heightMotion>
        <Lock size={13} />
        <span class="tk-banner-text">
          {#if readOnly === 'truncated'}
            Showing the first 8 MB of {humanSize(doc?.size ?? 0)} · read-only
          {:else if readOnly === 'handed'}
            Opened to read · read-only
          {:else}
            Not valid UTF-8, so some characters can’t be shown · read-only, so saving can’t damage the file
          {/if}
        </span>
      </div>
    {/if}

    <!-- Something else changed or deleted the file while this buffer has unsaved edits -->
    {#if isEditedHere && shownPath && doc?.disk === 'changed'}
      <div class="notice-bar tk-banner tk-warn" transition:heightMotion>
        <CircleAlert size={13} />
        <span class="tk-banner-text">Changed on disk since you opened it · saving would overwrite that change</span>
        <button class="tk-btn" onclick={reloadFromDisk}>Reload</button>
        <button class="tk-btn" onclick={() => shownPath && documents.keepMine(shownPath)}>Keep Mine</button>
      </div>
    {:else if isEditedHere && shownPath && doc?.disk === 'deleted'}
      <div class="notice-bar tk-banner tk-warn" transition:heightMotion>
        <CircleAlert size={13} />
        <span class="tk-banner-text">Deleted on disk · this window has the only copy</span>
        <button class="tk-btn" onclick={saveFile}>Save Again</button>
        <button class="tk-btn" onclick={() => shownPath && documents.keepMine(shownPath)}>Dismiss</button>
      </div>
    {/if}
    </div><!-- end .toolbar-wrap -->

    <!-- Content + info drawer. Wrapped so the drawer stays pinned under the
         document even when the toolbar is moved to the bottom (which reverses
         .main-panel's flex direction). -->
    <div class="content-area" style={diagramCardStyle} style:background-image={pageTint} style:--page-tint={pageTint}>
    <!-- content -->
    {#if isDocPreview}
      <div class="view-body">
        <!-- A deck's view is filled by the deck effects: a shadow root holding the slides and their CSS. -->
        <Sealed label="Preview of {fileName}" cls={fullWidth ? 'md-view selectable full-width' : 'md-view selectable'}
          style="font-size:{effectiveFontSize}px" pieces={isMarp ? undefined : previewPieces} onshown={(whole) => { shownWhole = whole; shownParts++; }} bind:el={mdViewEl}
          onwheel={onZoomWheel} onclick={onPreviewLinkClick} oncontextmenu={onDocContextMenu} />
        {#if showRail}
          <Outline items={outline} activeId={activeHeadingId} onSelect={scrollToHeading} />
        {/if}
        {#if zoomed}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div class="diagram-zoom" role="dialog" aria-modal="true" aria-label="Diagram" tabindex="-1"
               in:fadeMotion={{ speed: 'slow' }} out:fadeMotion
               bind:this={zoomEl}
               onclick={(e) => { if (e.target === e.currentTarget) zoomed = null; }}
               onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); zoomed = null; } }}>
            <div class="diagram-zoom-card" style={zoomed.card}>
              <div class="diagram-zoom-bar">
                <button onclick={() => zoomBy(-0.25)} aria-label="Zoom out"><Minus size={13} /></button>
                <span class="diagram-zoom-level">{Math.round(zoomed.scale * 100)}%</span>
                <button onclick={() => zoomBy(0.25)} aria-label="Zoom in"><Plus size={13} /></button>
                <button onclick={copyZoomedSvg}>Copy SVG</button>
                <button onclick={() => zoomed && exportBlockSvg(zoomed.svg, zoomed.block)}>Export SVG…</button>
                <button onclick={() => zoomed && exportBlockPng(zoomed.svg, zoomed.block)}>Export PNG…</button>
                <button onclick={() => (zoomed = null)} aria-label="Close"><X size={13} /></button>
              </div>
              <div class="diagram-zoom-view" style={zoomedSize}>
                <Sealed label="Diagram" cls="diagram-zoom-body" style="--zoom: {zoomed.scale}; --dw: {zoomed.width}"
                  html="<div>{zoomed.svg}</div>" />
              </div>
            </div>
          </div>
        {/if}
        {#if notice}
          <div class="nav-notice" role="status">{notice}</div>
        {/if}
      </div>

    <!-- One view for both engines: they differ only in which state they read. -->
    {:else if isDiagramPreview}
      <div class="view-body">
        <Sealed label="Diagram {fileName}" cls="puml-view" style="--zoom:{zoomScale}" html={diagramHtml} bind:el={diagramViewEl}
          onwheel={onZoomWheel} onclick={onPreviewLinkClick} oncontextmenu={onDiagramContextMenu}>
          {#if pumlRendering && pumlSvg}
            <div class="puml-badge">rendering…</div>
          {/if}
        </Sealed>
        {#if showRail && safeSvg && !previewError}
          <DiagramMap svg={safeSvg} scrollEl={diagramViewEl} zoom={zoomScale}
            sanitize={renderer ? renderer.sanitizeSvg : () => ''} />
        {/if}
        {#if notice}
          <div class="nav-notice" role="status">{notice}</div>
        {/if}
      </div>

    <!-- Interface, not notes: outside .view-body, whose text colours are the notes' own. -->
    {:else if isTablePreview}
      <div class="table-body">
        {#if doc?.status === 'error'}
          <pre class="puml-error selectable">{editContent}</pre>
        {:else if doc?.sheets && shownPath}
          {#key `${tabId}\n${shownPath}`}
            <WorkbookView
              bind:this={workbookView}
              bind:table={tableView}
              path={shownPath}
              generation={doc.generation}
              sheets={doc.sheets}
              saved={tabId ? layout.tabById(tabId)?.book : undefined}
              onBook={(b) => { if (tabId) layout.setBook(tabId, b); }}
              matcher={hasTerms ? activeMatcher : null}
              current={currentMatchIdx}
              onHits={(n) => (tableHits = n)}
              rules={settings.rulesInTables ? activeRules : []}
              zoom={zoomScale}
              history={historyOf(shownPath)}
              onSaveRows={saveTableRows}
              onFlash={flash}
              onWheel={onZoomWheel}
            />
          {/key}
        {:else if doc?.status === 'ready'}
          {#key `${tabId}\n${shownPath}`}
            <TableView
              bind:this={tableView}
              text={renderSource}
              json={isCsv ? undefined : isJsonLines(fileName) ? 'lines' : 'list'}
              saved={tabId ? layout.tabById(tabId)?.table : undefined}
              onView={(v) => { if (tabId) layout.setTable(tabId, v); }}
              matcher={hasTerms ? activeMatcher : null}
              current={currentMatchIdx}
              onHits={(n) => (tableHits = n)}
              rules={settings.rulesInTables ? activeRules : []}
              zoom={zoomScale}
              lineBase={doc.follow?.lineBase ?? 0}
              truncated={readOnly === 'truncated'}
              {following}
              onEdit={!isCsv || readOnly || following ? undefined : (next) => {
                // Shown at once, not after the pause that follows typing in the text.
                renderSource = next;
                setEditContent(next);
              }}
              history={historyOf(shownPath ?? '')}
              onSaveRows={saveTableRows}
              onLeave={autoSave}
              onGoToLine={goToTextLine}
              onFlash={flash}
              onWheel={onZoomWheel}
            />
          {/key}
        {/if}
        {#if notice}
          <div class="nav-notice" role="status">{notice}</div>
        {/if}
      </div>

    {:else}
      <div class="view-body">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="cm-host" onwheel={onZoomWheel}>
          <CodeEditor
            bind:this={codeEditor}
            bind:scrollEl={cmScrollEl}
            tabId={shownTab}
            text={editContent}
            readOnly={!!readOnly || loading}
            lineBase={doc?.follow?.lineBase ?? 0}
            language={isCsv ? null : hlLanguage}
            {fileName}
            fontSize={effectiveFontSize}
            rowHeight={rowH}
            tabSize={tabWidth}
            wrap={wrapText}
            syntaxHighlight={settings.syntaxHighlight}
            codeFolding={settings.codeFolding}
            deco={cmDeco}
            onChange={(read, length) => { if (shownPath) documents.typed(shownPath, read, length); }}
            onLeave={() => documents.settleTyped()}
            onBlur={autoSave}
            onHits={(h) => (cmHits = h)}
            codeLinks={isCode}
            onDefinition={(w) => goToDefinition(w)}
            onContextMenu={openContextMenu}
            onTraceLink={openTraceLink}
            folds={shownTab ? layout.tabById(shownTab)?.folds : undefined}
            onFolds={(lines) => { if (shownTab) layout.setFolds(shownTab, lines); }}
            onCursorLine={(n) => (cursorLine = n)}
            onInspectClick={(pos) => toolbox?.inspect(pos)}
            hints={hintsExt}
            invisibles={invisExt}
          />
          {#if followNew > 0}
            <!-- Following, scrolled up: the lines added since, and the way back to them (OCU-32) -->
            <button class="tk-btn follow-pill" onclick={followToEnd} transition:fadeMotion>
              <Logs size={12} />
              {followNew} new line{followNew === 1 ? '' : 's'}
            </button>
          {/if}
        </div>
        {#if showSymbols && isCode}
          <Outline
            items={symbolItems}
            activeId={currentSymbolId}
            onSelect={selectSymbol}
            emptyText="No symbols"
            label="Symbols"
          />
        {/if}
        <Toolbox
          bind:this={toolbox}
          editor={() => codeEditor}
          path={shownPath}
          {fileName}
          lang={hlLanguage}
          readOnly={!!readOnly}
          tabSize={tabWidth}
          pinnedTools={settings.pinnedTools ?? []}
          valueHints={settings.valueHints ?? 'off'}
          showInvisibles={!!settings.showInvisibles}
          regexFlavours={settings.regexFlavours ?? []}
          onFlash={flash}
          onCheck={onToolCheck}
        />
        {#if picker}
          <QuickPick
            title={picker.title}
            items={picker.items}
            filter={picker.filter}
            placeholder={picker.placeholder}
            onPick={(i) => {
              const pick = picker;
              picker = null;
              if (pick?.onPick) pick.onPick(i);
              else if (pick?.places[i]) codeNav.jump(pick.places[i]);
            }}
            onClose={() => { picker = null; codeEditor?.focus(); }}
          />
        {/if}
        {#if notice}
          <div class="nav-notice" role="status">{notice}</div>
        {/if}
        {#if showRail}
          <Minimap
            text={editContent}
            {pinnedHighlights}
            pinnedColors={PINNED_COLORS}
            matchLineIndices={cmHits.lines}
            currentMatchLine={cmHits.currentLine}
            scrollEl={cmScrollEl}
            onSeek={(ratio) => { if (cmScrollEl) cmScrollEl.scrollTop = ratio * cmScrollEl.scrollHeight; }}
          />
        {/if}
        {#if showLoadingVeil}
          <div class="loading-veil" aria-hidden="true"></div>
        {/if}
      </div>

    {/if}

    <!-- Info drawer. Height animates to whatever the content actually measures
         (via bind:clientHeight on the inner block), never a fixed guess. -->
    <div class="info-drawer tk-info-panel tk-edge-bottom" class:open={infoOpen} style="height:{infoOpen ? drawerH : 0}px" aria-hidden={!infoOpen}>
      <div class="info-inner" bind:clientHeight={drawerH}>
        {#if infoError}
          <div class="tk-info-msg tk-error">{infoError}</div>
        {:else if !fileInfo}
          <div class="tk-info-msg">Reading file details…</div>
        {:else}
          <dl class="tk-info-grid">
            <div class="tk-info-item"><dt>Name</dt><dd class="tk-sel">{fileInfo.name}</dd></div>
            <div class="tk-info-item"><dt>Format</dt><dd>{fileInfo.extension ? '.' + fileInfo.extension : '—'} · {fileInfo.file_kind}{fileInfo.is_binary ? ' · binary' : ''}</dd></div>
            <div class="tk-info-item">
              <dt>Detected</dt>
              <dd>
                {#if formatLabel}
                  {formatLabel}
                  <span class="tk-dim">({formatDetected ? 'from contents' : 'from extension'})</span>
                {:else}
                  <span class="tk-dim">Plain text</span>
                {/if}
              </dd>
            </div>
            <div class="tk-info-item"><dt>Size</dt><dd>{humanSize(fileInfo.size)} <span class="tk-dim">({fileInfo.size.toLocaleString()} bytes)</span></dd></div>
            <div class="tk-info-item"><dt>Created</dt><dd>{fmtDate(fileInfo.created)}</dd></div>
            <div class="tk-info-item"><dt>Modified</dt><dd>{fmtDate(fileInfo.modified)}</dd></div>
            <div class="tk-info-item"><dt>Accessed</dt><dd>{fmtDate(fileInfo.accessed)}</dd></div>
            {#if fileInfo.line_count !== null}
              <div class="tk-info-item"><dt>Lines</dt><dd>{fileInfo.line_count.toLocaleString()}</dd></div>
              <div class="tk-info-item"><dt>Words</dt><dd>{fileInfo.word_count?.toLocaleString() ?? '—'}</dd></div>
              <div class="tk-info-item"><dt>Characters</dt><dd>{fileInfo.char_count?.toLocaleString() ?? '—'}</dd></div>
              <div class="tk-info-item"><dt>Line endings</dt><dd>{fileInfo.line_ending ?? '—'}</dd></div>
            {/if}
            <div class="tk-info-item"><dt>Permissions</dt><dd class="tk-sel tk-mono">{fileInfo.permissions}</dd></div>
            {#if fileInfo.owner}
              <div class="tk-info-item"><dt>Owner</dt><dd class="tk-mono">{fileInfo.owner}</dd></div>
            {/if}
            <div class="tk-info-item"><dt>Indexed</dt><dd>{fileInfo.indexed ? 'Yes' : 'No'}</dd></div>
            <div class="tk-info-item tk-wide">
              <dt>Path</dt>
              <dd class="tk-sel tk-mono">{fileInfo.path}</dd>
              <button class="tk-copy-btn" onclick={() => copyValue(fileInfo!.path, 'path')} title="Copy path">
                {#if copiedField === 'path'}<Check size={12} />{:else}<Copy size={12} />{/if}
              </button>
            </div>
            <div class="tk-info-item tk-wide">
              <dt>MD5</dt>
              <dd class="tk-sel tk-mono">{fileInfo.md5 ?? 'file too large to hash'}</dd>
              {#if fileInfo.md5}
                <button class="tk-copy-btn" onclick={() => copyValue(fileInfo!.md5!, 'md5')} title="Copy MD5">
                  {#if copiedField === 'md5'}<Check size={12} />{:else}<Copy size={12} />{/if}
                </button>
              {/if}
            </div>
            <div class="tk-info-item tk-wide">
              <dt>SHA-256</dt>
              <dd class="tk-sel tk-mono">{fileInfo.sha256 ?? 'file too large to hash'}</dd>
              {#if fileInfo.sha256}
                <button class="tk-copy-btn" onclick={() => copyValue(fileInfo!.sha256!, 'sha256')} title="Copy SHA-256">
                  {#if copiedField === 'sha256'}<Check size={12} />{:else}<Copy size={12} />{/if}
                </button>
              {/if}
            </div>
          </dl>
        {/if}
      </div>
    </div>
    </div><!-- end .content-area -->
  {/if}
</main>

<style>
  .main-panel {
    flex: 1;
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
    overflow: hidden;
    min-width: 0;
    position: relative;
  }
  /* The notes paint their own surface (a scheme background, or their own
     opacity: lib/notesTheme). Each region then paints exactly one surface, so
     the two opacities never stack: the bars the window's, the content its own. */
  :global(:root[data-notes-surface="own"]) .main-panel { background: transparent; }
  :global(:root[data-notes-surface="own"]) .toolbar-wrap,
  :global(:root[data-notes-surface="own"]) .placeholder { background: var(--bg-panel); }
  :global(:root[data-notes-surface="own"]) .content-area { background: var(--content-bg); }
  /* On a scheme background, what the notes draw besides their text (quiet
     text, code blocks, rules) comes from the scheme too: the interface's
     tokens are redefined for the content only. */
  :global(:root[data-notes-bg="scheme"]) .view-body {
    --text-primary: var(--content-fg);
    --text-secondary: var(--content-fg-2);
    --text-snippet: var(--content-fg-3);
    --bg-code: var(--content-code-bg);
    --border-subtle: var(--content-line);
    --border-divider: var(--content-line-2);
    color-scheme: var(--content-color-scheme);
  }
  /* …but a notice floating over the notes is interface. */
  :global(:root[data-notes-bg="scheme"]) .nav-notice {
    --text-primary: var(--ui-text-primary);
    --text-secondary: var(--ui-text-secondary);
    --border-subtle: var(--ui-border-subtle);
    --border-divider: var(--ui-border-divider);
  }

  .main-panel.toolbar-bottom {
    flex-direction: column-reverse;
  }

  .toolbar-wrap {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }

  /* ---------- placeholder ---------- */
  /* The family's empty state (theme-kit .tk-empty), filling the panel. */
  .placeholder { flex: 1; }

  /* ---------- header ---------- */
  .panel-header {
    display: flex;
    align-items: center;
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--border-divider);
    gap: 8px;
    flex-shrink: 0;
    /* A bar: --bar-height (theme-kit, 26 px with its border); its buttons are .tk-small. */
    height: var(--bar-height, 26px);
    overflow: hidden;
    background: var(--bg-bar);
  }

  .toolbar-bottom .panel-header {
    border-bottom: none;
    border-top: 1px solid var(--border-divider);
  }

  .toolbar-bottom .find-bar,
  .toolbar-bottom :global(.find-wrap) {
    border-bottom: none;
    border-top: 1px solid var(--border-divider);
    order: -1;
  }

  .breadcrumb {
    display: flex;
    align-items: center;
    gap: 3px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  .crumb-dirs {
    flex: 0 1 auto;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    padding-right: 3px;
  }
  .sep   { opacity: 0.4; margin: 0 4px; }
  .crumb-file {
    flex: 0 0 auto;
    max-width: 100%;
    font-size: var(--font-size-sm);
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* The file's labels: a chip each, dots alone in a narrow pane; without one, a tag to add the first. */
  .labels {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 0 1 auto;
    min-width: 0;
    height: 20px;
    margin-left: 6px;
    padding: 0 3px;
    overflow: hidden;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
    font-family: var(--font-system);
    cursor: pointer;
  }
  .labels:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .labels.none { flex: none; opacity: 0.6; }
  .labels.none:hover { opacity: 1; }
  .label-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    height: 16px;
    padding: 0 6px 0 5px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--label) 16%, transparent);
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }
  .label-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--label); }
  .labels.narrow .label-name { display: none; }
  .labels.narrow .label-chip { padding: 0; background: none; }

  /* ---------- secondary toolbar ---------- */
  .tools-zone {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  /* Clips the buttons while the width animates; the inner row keeps its
     natural (max-content) width so it stays measurable even at width 0. */
  .tools-clip {
    overflow: hidden;
    flex-shrink: 0;
    transition: width var(--motion-base) var(--ease-standard);
  }

  .header-tools {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    width: max-content;
  }


  /* Icon buttons are theme-kit's .tk-icon-btn (controls.css). */

  /* JSON validate button states */
  /* A pinned toolbox tool: its name, small, like an icon button. */
  .text-btn {
    flex-shrink: 0;
    height: 24px;
    padding: 0 7px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    white-space: nowrap;
    cursor: pointer;
  }
  .text-btn:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .tk-icon-btn.ok  { color: #34c759; }
  .tk-icon-btn.err { color: #ff453a; }

  /* JSON validation error bar */
  /* The banners are the family's (theme-kit .tk-banner, .tk-warn, .tk-error: 30 px with the
     border, a long text wraps and grows); Kairo keeps them from shrinking, and the JSON
     error's text in the monospace face. */
  .json-error-bar, .notice-bar { flex-shrink: 0; }
  .json-error-text { font-family: var(--font-mono); }

  /* In-document find bar (second row) */
  .find-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px;
    border-bottom: 1px solid var(--border-divider);
    background: var(--bg-panel);
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .find-input {
    flex: 1;
    background: var(--bg-code);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    outline: none;
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    font-family: var(--font-system);
    padding: 3px 7px;
    min-width: 0;
  }
  .find-input::placeholder { color: var(--text-secondary); opacity: 0.6; }


  /* ---------- edit (removed — edit and view are now unified) ---------- */

  .diagram-zoom {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: rgba(20, 20, 24, 0.55);
    outline: none;
  }
  .diagram-zoom-card {
    display: flex;
    flex-direction: column;
    max-width: 100%;
    max-height: 100%;
    background: var(--diagram-card, #ffffff);
    color: var(--diagram-ink, #1c1c1e);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-dialog);
    overflow: hidden;
  }
  .diagram-zoom-view { display: flex; max-width: 100%; min-height: 0; }
  .diagram-zoom-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid color-mix(in srgb, var(--diagram-ink, #1c1c1e) 12%, transparent);
    font-size: var(--font-size-sm);
  }
  .diagram-zoom-bar button {
    border: none;
    border-radius: 4px;
    padding: 2px 8px;
    background: color-mix(in srgb, var(--diagram-ink, #1c1c1e) 6%, transparent);
    color: color-mix(in srgb, var(--diagram-ink, #1c1c1e) 85%, transparent);
    cursor: pointer;
    white-space: nowrap;
  }
  .diagram-zoom-bar button:hover { background: color-mix(in srgb, var(--diagram-ink, #1c1c1e) 12%, transparent); }
  .diagram-zoom-bar button:last-child { margin-left: auto; }
  .diagram-zoom-level { min-width: 42px; text-align: center; font-variant-numeric: tabular-nums; }
  .puml-badge {
    position: absolute;
    top: 10px;
    right: 12px;
    padding: 2px 8px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.5);
    color: #fff;
    font-size: var(--font-size-xs);
    pointer-events: none;
  }

  /* Multi-page navigation (newpage) — a toolbar group, kept visually together
     so the page counter reads as one control rather than three buttons. */
  .pager-group {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 2px;
    border-radius: 10px;
    background: var(--bg-code);
  }
  .pager-count {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    min-width: 30px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  /* ---------- content area (document + info drawer) ---------- */
  .content-area {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  /* ---------- info drawer ---------- */
  /* The family's info panel (theme-kit .tk-info-panel.tk-edge-bottom, TK10): its surface, border
     and soft shadow, the label/value grid (.tk-info-grid, .tk-info-item), the copy buttons. Kairo's
     own: it is docked under the document and its height follows its content (measured on
     .info-inner, which therefore holds the padding); max-height is a safety net for long values. */
  .info-drawer {
    flex-shrink: 0;
    overflow: hidden;
    max-height: 45%;
    padding: 0;
    transition: height var(--motion-base) var(--ease-standard);
  }
  .info-drawer[aria-hidden='true'] { border-top-color: transparent; box-shadow: none; }
  /* Only scroll once open: the inner block must stay unconstrained so its natural height can be
     measured while the drawer is shut. */
  .info-drawer.open { overflow-y: auto; }
  .info-inner { padding: 12px 16px 14px; }

  /* A passing message over the editor. */
  .nav-notice {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 25;
    max-width: calc(100% - 32px);
    padding: 5px 12px;
    border-radius: 6px;
    background: var(--bg-raised);
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    box-shadow: var(--shadow-popover);
    pointer-events: none;
  }

  /* ---------- code view ---------- */
  .table-body { position: relative; display: flex; flex: 1; min-height: 0; }

  .view-body {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    position: relative;
  }

  :global(:root[data-theme="light"]) .loading-veil { background: rgba(255, 255, 255, 0.45); }

  .loading-veil {
    position: absolute;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.16);
    color: var(--text-secondary);
    font-size: var(--font-size-sm);
    letter-spacing: 0.01em;
    pointer-events: none;
    -webkit-backdrop-filter: blur(0.75px);
    backdrop-filter: blur(0.75px);
  }

  .cm-host {
    flex: 1;
    min-width: 0;
    display: flex;
    position: relative;
  }
  /* Follow's "new lines" pill (OCU-32): a family button, floating over the end of the text. */
  .follow-pill {
    position: absolute;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    /* Over the text: the popovers' opaque surface (a button's own is painted at the window's opacity). */
    background: var(--bg-raised);
    box-shadow: var(--shadow-popover);
  }
  /* Find hits sit inline in CodeMirror's text: no padding, which would shift it. */
  .cm-host :global(.find-hit) { padding: 0; }

  /* Search hits, in rendered HTML and in the editor (so :global); the current
     hit is stronger than the rest. */
  :global(.find-hit) { background: #ffcc00; color: #1c1c1e; border-radius: 2px; padding: 0 1px; }
  :global(.find-hit.current) { background: #ff9500; box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.35); }
:global(:root[data-theme="dark"]) :global(.find-hit) { background: #805a00; color: #fff; }
:global(:root[data-theme="dark"]) :global(.find-hit.current) { background: #c77b00; color: #fff; }


</style>
