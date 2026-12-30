<script lang="ts">
  /**
   * The sidebar's Find view: find in the indexed folders or the open
   * files, with include / exclude patterns and context lines; every hit listed
   * by file. Results stream in while the search runs (⏎ or a pause in typing
   * starts one, Stop ends it). A finished search can be opened as a Markdown
   * report or saved as CSV / JSON.
   *
   * Replace (the row under the query): each hit shows what it becomes, and a
   * checkbox per file and per hit leaves it out. Replace All asks first,
   * saying what happens to each file: written to disk (its original kept, so
   * the batch can be undone), changed in its open tab, or skipped and why.
   */
  import { untrack } from 'svelte';
  import { ChevronDown, ChevronRight, FileText, MoreHorizontal, Square, ListCollapse, ReplaceAll, Pencil, X } from '$lib/icons';
  import SearchToggles from './SearchToggles.svelte';
  import { isWorkbook } from '$lib/preview';
  import { isMac } from '$lib/shortcuts';
  import { findView, hitKey, isFixed } from '$lib/findView.svelte';
  import { searchState } from '$lib/searchState.svelte';
  import { buildMatcher, parseTerms } from '$lib/searchQuery';
  import { splitLabels } from '$lib/labels';
  import { parseTemplate, matchAt, replacementFor } from '$lib/replaceTemplate';
  import { dialog } from '$lib/dialog.svelte';
  import type { CompareSource } from '$lib/compare';
  import { allowReplaceIn } from '$lib/tauri';
  import { describePlan, changedFiles } from '$lib/replaceRun';
  import { parseRecipe, loadRecipes, saveRecipes, type Recipe } from '$lib/recipes';
  import { findHistory, replaceHistory, HistoryCursor } from '$lib/findHistory';
  import { showContextMenu } from '$lib/contextMenu';
  import type { FindFile, FindHit } from '$lib/tauri';
  import type { Place } from '$lib/codeNav.svelte';

  interface Props {
    /** The indexed folders, for showing paths relative to them. */
    roots: string[];
    onOpenPlace: (place: Place) => void;
    onOpenFile: (path: string) => void;
    /** Show two texts side by side (a file before and after Replace All). */
    onCompare: (a: CompareSource, b: CompareSource) => void;
  }

  let { roots, onOpenPlace, onOpenFile, onCompare }: Props = $props();

  let queryInput: HTMLInputElement | undefined = $state();
  const cursor = new HistoryCursor(findHistory);
  let collapsed = $state(new Set<string>());
  let notice = $state<{ text: string; undo?: boolean; again?: boolean } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  const replaceCursor = new HistoryCursor(replaceHistory);
  let busy = $state(false);

  // Focus when asked (⇧⌘F, the menu, a query sent from the title bar).
  $effect(() => {
    if (findView.focusSeq === 0) return;
    // After the sidebar and this view are shown.
    setTimeout(() => { queryInput?.focus(); queryInput?.select(); }, 0);
  });

  // Search as you type, after a pause; any field or option counts.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const key = findView.key();
    // Already searched for (Enter, or a query sent here from the title bar).
    if (key === untrack(() => findView.lastRunKey)) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      collapsed = new Set();
      void findView.run();
    }, 350);
    return () => clearTimeout(timer);
  });

  function runNow() {
    clearTimeout(timer);
    collapsed = new Set();
    findHistory.push(findView.query);
    void findView.run();
  }

  function onQueryKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const next = e.key === 'ArrowUp' ? cursor.up(findView.query) : cursor.down();
      if (next !== null) {
        e.preventDefault();
        findView.query = next;
      }
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      runNow();
    } else if (e.key === 'Escape' && findView.running) {
      e.preventDefault();
      findView.cancel();
    }
  }

  function onFieldKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      runNow();
    }
  }

  // ── Paths ──────────────────────────────────────────────────────────────────
  function where(path: string): { name: string; dir: string } {
    const root = roots.filter((r) => path.startsWith(r + '/')).sort((a, b) => b.length - a.length)[0];
    const rel = root ? path.slice(root.length + 1) : path;
    const i = rel.lastIndexOf('/');
    return { name: rel.slice(i + 1), dir: i > 0 ? rel.slice(0, i) : '' };
  }

  // ── Rows (virtualised: only those in view are drawn) ──────────────────────
  type Row =
    | { kind: 'file'; key: string; file: FindFile }
    | { kind: 'hit'; key: string; file: FindFile; hit: FindHit; off: boolean; n: number; first: boolean }
    | { kind: 'ctx'; key: string; line: number | null; text: string }
    | { kind: 'gap'; key: string }
    | { kind: 'more'; key: string; file: FindFile };

  const rows = $derived.by(() => {
    const out: Row[] = [];
    let n = 0; // the counter (\#) each kept hit would get
    for (const f of findView.files) {
      const fileOff = findView.excludedFiles.has(f.path);
      out.push({ kind: 'file', key: f.path, file: f });
      if (collapsed.has(f.path)) continue;
      // Each line once: a hit's line isn't repeated as another hit's context.
      const hitLines = new Set(f.hits.map((h) => h.line));
      let shown = 0;
      let lastHitLine = 0;
      for (const h of f.hits) {
        const first = h.line - h.before.length;
        if (shown > 0 && (h.before.length || h.after.length) && first > shown + 1) {
          out.push({ kind: 'gap', key: `${f.path}#gap${h.line}` });
        }
        h.before.forEach((t, i) => {
          const n = first + i;
          if (n > shown && !hitLines.has(n)) {
            out.push({ kind: 'ctx', key: `${f.path}#c${n}`, line: isWorkbook(f.path) ? null : n, text: t });
            shown = n;
          }
        });
        const off = fileOff || isFixed(f) || findView.excludedHits.has(hitKey(f.path, h.line, h.col));
        if (!off) n++;
        out.push({ kind: 'hit', key: `${f.path}#${h.line}:${h.col}`, file: f, hit: h, off, n, first: h.line !== lastHitLine });
        lastHitLine = h.line;
        shown = Math.max(shown, h.line);
        h.after.forEach((t, i) => {
          const n = h.line + 1 + i;
          if (n > shown && !hitLines.has(n)) {
            out.push({ kind: 'ctx', key: `${f.path}#c${n}`, line: isWorkbook(f.path) ? null : n, text: t });
            shown = n;
          }
        });
      }
      if (f.hits.length < f.total) out.push({ kind: 'more', key: `${f.path}#more`, file: f });
    }
    return out;
  });

  /** Every row is 22 px, as the family's sidebar rows (theme-kit STYLE.md, Sidebar). */
  const ROW_H = 22;
  const TIMES = 'Logs only: entries from / until these times (by the YYYY-MM-DD HH:MM in each line). Other files are left out when either is set.';
  let scrollTop = $state(0);
  let viewH = $state(400);
  let scroller: HTMLDivElement | undefined = $state();
  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW_H) - 10));
  const last = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewH) / ROW_H) + 10));
  const visible = $derived(rows.slice(first, last));

  // A new search starts at the top.
  $effect(() => {
    if (findView.files.length === 0 && scroller) {
      scroller.scrollTop = 0;
      scrollTop = 0;
    }
  });

  function toggle(path: string) {
    const next = new Set(collapsed);
    if (next.has(path)) next.delete(path); else next.add(path);
    collapsed = next;
  }

  function collapseAll() {
    const allClosed = findView.files.every((f) => collapsed.has(f.path));
    collapsed = allClosed ? new Set() : new Set(findView.files.map((f) => f.path));
  }

  /** The hit's line without its indent, split around the hit. */
  function parts(h: FindHit): [string, string, string] {
    const indent = h.text.length - h.text.trimStart().length;
    const cut = Math.min(indent, h.mark[0]);
    const t = h.text.slice(cut);
    return [t.slice(0, h.mark[0] - cut), t.slice(h.mark[0] - cut, h.mark[1] - cut), t.slice(h.mark[1] - cut)];
  }

  // ── Replace ────────────────────────────────────────────────────────────────
  const previewing = $derived(findView.showReplace);
  const tpl = $derived(parseTemplate(findView.replacement, searchState.options.regex));
  /** The query without the labels it asks for. */
  const findText = $derived(splitLabels(findView.query, searchState.options.regex).text);
  const previewRe = $derived.by(() => {
    const m = buildMatcher(findText, searchState.options);
    return m.isRegex ? (m.regexes[0] ?? null) : null;
  });

  /** What a hit becomes (worked out on its line; Replace All works on the whole file). */
  function previewOf(h: FindHit, n: number): string {
    return replacementFor(tpl, matchAt(previewRe, h.text, h.mark[0], h.mark[1]), n, searchState.preserveCase);
  }

  /** A file's box: on, off, or partly (some of its hits left out). */
  function fileState(f: FindFile): 'on' | 'off' | 'part' {
    if (findView.excludedFiles.has(f.path) || isFixed(f)) return 'off';
    return f.hits.some((h) => findView.excludedHits.has(hitKey(f.path, h.line, h.col))) ? 'part' : 'on';
  }

  function onReplaceKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const next = e.key === 'ArrowUp' ? replaceCursor.up(findView.replacement) : replaceCursor.down();
      if (next !== null) {
        e.preventDefault();
        findView.replacement = next;
      }
      return;
    }
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void replaceAll();
    }
  }

  const count = (n: number, one: string, many: string) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

  /** Ask, saying what will happen to each file; then replace. */
  async function replaceAll() {
    if (!findView.canReplace || busy) return;
    busy = true;
    try {
      let plan = await findView.plan();
      // A folder that isn't indexed: Replace All may change files there only
      // once the user allows it (a native dialog), then the plan is redone.
      if (plan.approval && (await allowReplaceIn(plan.approval))) plan = await findView.plan();
      const lines = describePlan(plan, (p) => where(p).name);
      const skipsBefore = plan.files.filter((f) => f.outcome === 'skip').length;
      if (!plan.replaced) {
        await dialog.alert('Nothing to replace', lines.join('\n\n') || undefined);
        return;
      }
      // Several words are several searches: without a word here, “old name” → “new”
      // turns every “old” and every “name” into “new”.
      const words = searchState.options.regex ? 1 : parseTerms(findText).length;
      if (words > 1) {
        lines.unshift(`Each of the ${words} words is replaced by itself, wherever it stands. To replace them only where they stand together, put quotes around them: "${findText.trim().replaceAll('"', '')}"`);
      }
      const go = await dialog.choose(
        `Replace ${count(plan.replaced, 'match', 'matches')} in ${count(changedFiles(plan), 'file', 'files')}?`,
        [
          { label: 'Cancel', value: 'cancel', cancel: true },
          { label: `Replace ${plan.replaced.toLocaleString()}`, value: 'replace', primary: true },
        ],
        `“${findView.query}” → “${findView.replacement}”\n\n${lines.join('\n\n')}`,
      );
      if (go !== 'replace') return;
      findHistory.push(findView.query);
      replaceHistory.push(findView.replacement);
      const done = await findView.apply();
      const files = done.files.filter((f) => f.outcome === 'write' || f.outcome === 'buffer').length;
      const late = done.files.filter((f) => f.outcome === 'skip').length - skipsBefore;
      say(
        `Replaced ${count(done.replaced, 'match', 'matches')} in ${count(files, 'file', 'files')}`
          + (late > 0 ? ` · ${count(late, 'file', 'files')} changed meanwhile, skipped` : ''),
        { undo: true, again: true, stay: true },
      );
    } catch (e) {
      say(`Replace All failed: ${e}`);
    } finally {
      busy = false;
    }
  }

  // ── Recipes: saved lists of find → replace steps ───────────────────────────
  let showRecipes = $state(false);
  let recipes = $state<Recipe[]>(loadRecipes());
  /** The saved recipe being edited ('' = a new one). */
  let recipeSel = $state('');
  let recipeName = $state('');
  let recipeText = $state('');
  let csvInput: HTMLInputElement | undefined = $state();
  const parsed = $derived(parseRecipe(recipeText));
  const scopeLabel = $derived(
    findView.scope === 'folder' ? shortPath(findView.folder) : findView.scope === 'open' ? 'the open files' : 'the indexed folders',
  );

  function pickRecipe(name: string) {
    recipeSel = name;
    const r = recipes.find((x) => x.name === name);
    recipeName = r?.name ?? '';
    recipeText = r?.text ?? '';
  }

  function saveRecipe() {
    const name = recipeName.trim();
    if (!name) return;
    const next = recipes.filter((r) => r.name !== name && r.name !== recipeSel);
    next.push({ name, text: recipeText });
    next.sort((a, b) => a.name.localeCompare(b.name));
    recipes = next;
    recipeSel = name;
    saveRecipes(next);
    say(`Saved “${name}”`);
  }

  async function deleteRecipe() {
    if (!recipeSel || !(await dialog.confirm(`Delete the recipe “${recipeSel}”?`, { okLabel: 'Delete', danger: true }))) return;
    recipes = recipes.filter((r) => r.name !== recipeSel);
    saveRecipes(recipes);
    pickRecipe('');
  }

  async function importCsv(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    recipeText = await file.text();
    if (!recipeName.trim()) recipeName = file.name.replace(/\.[^.]+$/, '');
  }

  async function runRecipe() {
    const steps = parsed.steps;
    if (!steps.length || parsed.errors.length || busy) return;
    const name = recipeName.trim() || 'Untitled recipe';
    busy = true;
    try {
      let plan = await findView.planRecipe(name, steps);
      if (plan.approval && (await allowReplaceIn(plan.approval))) plan = await findView.planRecipe(name, steps);
      const lines = describePlan(plan, (p) => where(p).name);
      if (!plan.replaced) {
        await dialog.alert('Nothing to change', lines.join('\n\n') || `No step finds anything in ${scopeLabel}.`);
        return;
      }
      const go = await dialog.choose(
        `Run “${name}”: ${count(plan.replaced, 'change', 'changes')} in ${count(changedFiles(plan), 'file', 'files')}?`,
        [
          { label: 'Cancel', value: 'cancel', cancel: true },
          { label: 'Run', value: 'run', primary: true },
        ],
        `${count(steps.length, 'step', 'steps')}, in order, on ${scopeLabel}.\n\n${lines.join('\n\n')}`,
      );
      if (go !== 'run') return;
      const done = await findView.applyRecipe(name, steps);
      say(`“${name}”: ${count(done.replaced, 'change', 'changes')} in ${count(done.files, 'file', 'files')}`, { undo: true, stay: true });
    } catch (e) {
      say(`The recipe failed: ${e}`);
    } finally {
      busy = false;
    }
  }

  // ── Editing lines in the results ─────────────────────────────────────────
  /** Hit lines are text fields: edit them, then Apply writes them back. */
  let editing = $state(false);

  function toggleEditing() {
    editing = !editing;
    if (editing) findView.showReplace = false;
  }

  /** Whether a hit's line can be edited here: the whole line is shown, and the file can be written. */
  const editable = (r: { file: FindFile; hit: FindHit; first: boolean }) => r.first && !r.hit.cut && !isFixed(r.file);

  async function applyEditsNow() {
    const edits = [...findView.edits.values()];
    if (!edits.length || busy) return;
    const files = new Set(edits.map((e) => e.path)).size;
    const ok = await dialog.confirm(`Write ${count(edits.length, 'edited line', 'edited lines')} in ${count(files, 'file', 'files')}?`, {
      okLabel: 'Write',
      detail: 'A file is written only if every line you edited in it still reads as the search found it. Files on disk keep a copy for Undo; open tabs change and stay unsaved.',
    });
    if (!ok) return;
    busy = true;
    try {
      const done = await findView.applyEdits();
      const skipped = done.result.files.filter((f) => f.outcome === 'skip');
      editing = false;
      say(
        `Wrote ${count(done.replaced, 'line', 'lines')} in ${count(done.files, 'file', 'files')}`
          + (skipped.length ? ` · ${count(skipped.length, 'file', 'files')} skipped` : ''),
        { undo: true, again: true, stay: true },
      );
      if (skipped.length) {
        await dialog.alert(
          `${count(skipped.length, 'file', 'files')} not written`,
          skipped.map((f) => `${where(f.path).name}: ${f.reason ?? 'skipped'}`).join('\n'),
        );
      }
    } catch (e) {
      say(`Writing the edits failed: ${e}`);
    } finally {
      busy = false;
    }
  }

  async function undo() {
    notice = null;
    try {
      const r = await findView.undoLast();
      say(
        `Undone: ${count(r.restored, 'file', 'files')} back as they were`
          + (r.skipped ? ` · ${count(r.skipped, 'file', 'files')} edited since, left as they are` : ''),
        { again: true },
      );
    } catch (e) {
      say(`Undo failed: ${e}`);
    }
  }

  async function previewChanges(f: FindFile) {
    try {
      const p = await findView.previewFile(f.path);
      if (p.reason) return say(`${where(f.path).name}: ${p.reason}`);
      const n = where(f.path).name;
      onCompare({ kind: 'text', label: `${n} — now`, text: p.before }, { kind: 'text', label: `${n} — after Replace All`, text: p.after });
    } catch (e) {
      say(String(e));
    }
  }

  // ── Summary and actions ────────────────────────────────────────────────────
  const fmt = (n: number) => n.toLocaleString();
  const mb = (bytes: number) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6).toLocaleString()} MB`);

  /** The last two parts of a path (the whole path is in the tooltip). */
  function shortPath(p: string): string {
    const parts = p.split('/').filter(Boolean);
    return parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : p;
  }

  /** Folder…: the recent folders to pick from, or straight to the system dialog. */
  function folderChip(e: MouseEvent) {
    const recents = findView.recentFolders;
    if (!recents.length) {
      void findView.chooseFolder();
      return;
    }
    const b = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void showContextMenu(
      [
        ...recents.map((f) => ({ label: f, action: () => findView.useFolder(f) })),
        'separator' as const,
        { label: 'Choose Folder…', action: () => void findView.chooseFolder() },
      ],
      { x: b.left, y: b.bottom + 2 },
    );
  }
  const plural = (n: number, one: string, many: string) => `${fmt(n)} ${n === 1 ? one : many}`;

  const foundHits = $derived(findView.files.reduce((n, f) => n + f.total, 0));
  const summary = $derived.by(() => {
    if (findView.error) return findView.error;
    if (!findView.query.trim()) return '';
    const s = findView.stats;
    if (findView.running || !s) {
      const p = findView.progress;
      const read = p ? ` · ${plural(p.filesSearched, 'file', 'files')}, ${mb(p.bytesRead)} read` : '';
      return `Searching… ${plural(foundHits, 'match', 'matches')} in ${plural(findView.files.length, 'file', 'files')}${read}`;
    }
    if (s.hits === 0) return `No matches in ${plural(s.filesSearched, 'file', 'files')}${s.cancelled ? ' (stopped)' : ''}`;
    let t = `${plural(s.hits, 'match', 'matches')} in ${plural(s.filesMatched, 'file', 'files')} · ${(s.elapsedMs / 1000).toFixed(2)} s`;
    if (s.skipped) t += ` · ${plural(s.skipped, 'file', 'files')} skipped (binary or too large)`;
    if (s.noSyntax) t += ` · ${plural(s.noSyntax, 'file', 'files')} left out (code and comments can't be told apart)`;
    if (s.notLogs) t += ` · ${plural(s.notLogs, 'file', 'files')} left out (not logs)`;
    if (s.cancelled) t += ' · stopped';
    return t;
  });

  async function openReport() {
    try {
      const path = await findView.writeReport();
      if (path) onOpenFile(path);
    } catch (e) {
      say(String(e));
    }
  }

  function say(text: string, o: { undo?: boolean; again?: boolean; stay?: boolean } = {}) {
    notice = { text, undo: o.undo, again: o.again };
    clearTimeout(noticeTimer);
    if (!o.stay) noticeTimer = setTimeout(() => (notice = null), 6000);
  }

  function moreMenu(e: MouseEvent) {
    const b = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void showContextMenu(
      [
        { label: 'Open as Report', enabled: findView.canReport, action: () => void openReport() },
        'separator',
        { label: 'Save as CSV…', enabled: findView.canReport, action: () => void findView.exportAs('csv').catch((x) => say(String(x))) },
        { label: 'Save as JSON…', enabled: findView.canReport, action: () => void findView.exportAs('json').catch((x) => say(String(x))) },
        'separator',
        { label: showRecipes ? 'Hide Recipes' : 'Recipes…', action: () => (showRecipes = !showRecipes) },
        'separator',
        { label: 'Clear Results', action: () => findView.clear() },
      ],
      { x: b.left, y: b.bottom + 2 },
    );
  }

  function fileMenu(e: MouseEvent, f: FindFile) {
    e.preventDefault();
    const { dir } = where(f.path);
    const add = (pattern: string) => {
      const list = findView.exclude.split(',').map((s) => s.trim()).filter(Boolean);
      if (!list.includes(pattern)) list.push(pattern);
      findView.exclude = list.join(', ');
    };
    void showContextMenu(
      [
        { label: 'Open', action: () => onOpenFile(f.path) },
        'separator',
        { label: 'Preview Changes', enabled: findView.showReplace && findView.canReplace && !isFixed(f), action: () => void previewChanges(f) },
        {
          label: findView.excludedFiles.has(f.path) ? 'Include in Replace' : 'Leave Out of Replace',
          enabled: !isFixed(f),
          action: () => findView.toggleFile(f.path),
        },
        'separator',
        { label: 'Exclude This File', action: () => add(where(f.path).name) },
        { label: dir ? `Exclude Folder “${dir}”` : 'Exclude Folder', enabled: !!dir, action: () => add(dir + '/') },
      ],
      { x: e.clientX, y: e.clientY },
    );
  }
</script>

<div class="fv">
  <div class="fields">
    <div class="line">
    <button
      class="tk-icon-btn twisty"
      onclick={() => { findView.showReplace = !findView.showReplace; if (findView.showReplace) editing = false; }}
      title={findView.showReplace ? 'Hide replace' : 'Replace'}
      aria-expanded={findView.showReplace}
    >
      {#if findView.showReplace}<ChevronDown size={13} />{:else}<ChevronRight size={13} />{/if}
    </button>
    <div class="line field grow">
      <input
        bind:this={queryInput}
        bind:value={findView.query}
        class="input"
        placeholder="Find in files"
        aria-label="Find in files"
        spellcheck="false"
        autocomplete="off"
        oninput={() => cursor.reset()}
        onkeydown={onQueryKeydown}
      />
      <span class="toggles" onmousedown={(e) => e.preventDefault()} role="presentation"><SearchToggles /></span>
    </div>
    </div>

    {#if findView.showReplace}
      <div class="line">
        <span class="twisty"></span>
        <div class="line field grow">
          <input
            bind:value={findView.replacement}
            class="input"
            placeholder={searchState.options.regex ? 'Replace ($1, ${name}, \\U…)' : 'Replace'}
            aria-label="Replace with"
            spellcheck="false"
            autocomplete="off"
            oninput={() => replaceCursor.reset()}
            onkeydown={onReplaceKeydown}
          />
          <button
            type="button"
            class="ab"
            class:on={searchState.preserveCase}
            aria-pressed={searchState.preserveCase}
            title="Preserve case"
            onmousedown={(e) => e.preventDefault()}
            onclick={() => searchState.togglePreserveCase()}
          >AB</button>
        </div>
        <button
          class="tk-icon-btn"
          onclick={replaceAll}
          disabled={!findView.canReplace || !findView.replaceCount || busy}
          title="Replace All ({findView.replaceCount.toLocaleString()}) — {isMac ? '⌘' : 'Ctrl+'}⏎"
        >
          <ReplaceAll size={14} />
        </button>
      </div>
    {/if}

    <div class="chips" role="radiogroup" aria-label="Where to find">
      <button class="chip" class:on={findView.scope === 'open'} role="radio" aria-checked={findView.scope === 'open'}
        onclick={() => (findView.scope = 'open')} title="The documents open in this window, unsaved edits included">Open files</button>
      <button class="chip" class:on={findView.scope === 'indexed'} role="radio" aria-checked={findView.scope === 'indexed'}
        onclick={() => (findView.scope = 'indexed')} title="Every indexed folder">Indexed folders</button>
      <button class="chip" class:on={findView.scope === 'folder'} role="radio" aria-checked={findView.scope === 'folder'}
        onclick={folderChip} title="A folder on disk, searched directly without indexing it">Folder…</button>
    </div>

    {#if findView.scope === 'folder' && findView.folder}
      <div class="line folder" title={findView.folder}>
        <span class="folder-path">{shortPath(findView.folder)}</span>
        <button class="link" onclick={() => void findView.chooseFolder()}>Change…</button>
      </div>
    {/if}

    <input
      class="input"
      bind:value={findView.include}
      placeholder="Files to include: *.yml, deploy/**"
      aria-label="Files to include"
      spellcheck="false"
      autocomplete="off"
      onkeydown={onFieldKeydown}
    />
    <input
      class="input"
      bind:value={findView.exclude}
      placeholder="Files to exclude: archive, *.min.js"
      aria-label="Files to exclude"
      spellcheck="false"
      autocomplete="off"
      onkeydown={onFieldKeydown}
    />

    <!-- Labels in one column, fields in the next (theme-kit STYLE.md "Sidebar"). -->
    <div class="opts">
      <label class="opt" title="Code, comments and strings are told apart in the languages Kairo parses (and Markdown: code blocks vs. text). Other files are left out when this is set.">
        <span>In</span>
        <select class="wide" bind:value={findView.syntax} aria-label="Where in a file">
          <option value="anywhere">Anywhere</option>
          <option value="code">Code</option>
          <option value="comments">Comments &amp; text</option>
          <option value="strings">Strings</option>
        </select>
      </label>
      <label class="opt" title="Logs only (.log, rotated .log.N, .out): lines at this level or above. A stack trace's lines go with their entry. Other files are left out when this is set.">
        <span>Level</span>
        <select bind:value={findView.logLevel} aria-label="Log level">
          <option value="any">Any</option>
          <option value="error">Error</option>
          <option value="warn">Warn+</option>
          <option value="info">Info+</option>
          <option value="debug">Debug+</option>
        </select>
      </label>
      <label class="opt second" title="Context lines shown around each match">
        <span>Context</span>
        <select bind:value={findView.contextLines} aria-label="Context lines">
          {#each [0, 1, 2, 3, 4, 5] as n (n)}<option value={n}>{n}</option>{/each}
        </select>
      </label>
      {#if findView.scope === 'folder'}
        <label class="opt" title="Skip files larger than this">
          <span>Max</span>
          <select class="wide" bind:value={findView.maxFileMb} aria-label="Largest file searched">
            {#each [10, 100, 500, 2000] as mb (mb)}<option value={mb}>{mb >= 1000 ? `${mb / 1000} GB` : `${mb} MB`}</option>{/each}
          </select>
        </label>
      {/if}
      <label class="opt" title={TIMES}><span>From</span><input type="datetime-local" class="when wide" bind:value={findView.logSince} aria-label="Log entries from" /></label>
      <label class="opt" title={TIMES}><span>To</span><input type="datetime-local" class="when wide" bind:value={findView.logUntil} aria-label="Log entries until" /></label>
      {#if findView.logSince || findView.logUntil}
        <button class="link quiet clear" onclick={() => { findView.logSince = ''; findView.logUntil = ''; }}>Clear</button>
      {/if}
      <div class="checks">
        {#if findView.scope === 'indexed'}
          <label class="check" title="Read large files whole, not only their last part (slower)">
            <input type="checkbox" bind:checked={findView.fullLogScan} />
            Whole files
          </label>
        {:else if findView.scope === 'folder'}
          <label class="check" title="Leave out what .gitignore and .ignore files list">
            <input type="checkbox" checked={!findView.noIgnore} onchange={(e) => (findView.noIgnore = !(e.currentTarget as HTMLInputElement).checked)} />
            .gitignore
          </label>
          <label class="check" title="Search hidden files and folders too">
            <input type="checkbox" bind:checked={findView.hidden} />
            Hidden
          </label>
        {/if}
      </div>
    </div>
  </div>

  {#if showRecipes}
    <div class="recipes">
      <div class="line">
        <select class="grow" aria-label="Saved recipes" value={recipeSel} onchange={(e) => pickRecipe((e.currentTarget as HTMLSelectElement).value)}>
          <option value="">New recipe</option>
          {#each recipes as r (r.name)}<option value={r.name}>{r.name}</option>{/each}
        </select>
        <button class="link" onclick={() => csvInput?.click()} title="Read the steps from a CSV or tab-separated file">Import…</button>
        <button class="link quiet" onclick={() => (showRecipes = false)} aria-label="Close recipes"><X size={12} /></button>
        <input type="file" accept=".csv,.tsv,.txt" class="hidden-file" bind:this={csvInput} onchange={importCsv} />
      </div>
      <input class="input" bind:value={recipeName} placeholder="Recipe name" aria-label="Recipe name" spellcheck="false" />
      <textarea
        class="input recipe-text"
        bind:value={recipeText}
        rows="5"
        spellcheck="false"
        aria-label="Recipe steps"
        placeholder={'find,replace,flags — one step per line\nflags: r regex · c match case · w whole word\ncolour,color\n(\\d+)ms,$1 ms,r'}
      ></textarea>
      {#if parsed.errors.length}<div class="recipe-errors">{parsed.errors.join(' · ')}</div>{/if}
      <div class="line">
        <span class="hint grow">{count(parsed.steps.length, 'step', 'steps')}, in order, on {scopeLabel}</span>
        <button class="link" onclick={saveRecipe} disabled={!recipeName.trim() || !parsed.steps.length}>Save</button>
        {#if recipeSel}<button class="link quiet" onclick={deleteRecipe}>Delete</button>{/if}
        <button class="tk-icon-btn run" onclick={runRecipe} disabled={!parsed.steps.length || parsed.errors.length > 0 || busy} title="Run the recipe (asks first)">
          <ReplaceAll size={14} />
        </button>
      </div>
    </div>
  {/if}

  {#if findView.running}<div class="progress tk-progress tk-indeterminate" aria-hidden="true"><i class="tk-progress-fill"></i></div>{/if}

  <div class="summary" class:error={!!findView.error}>
    <span class="summary-text" title={summary}>{summary}</span>
    <span class="actions">
      {#if findView.running}
        <button class="tk-icon-btn tk-small" onclick={() => findView.cancel()} title="Stop (Esc)"><Square size={12} /></button>
      {/if}
      <button class="tk-icon-btn tk-small" onclick={openReport} disabled={!findView.canReport || !findView.stats?.hits} title="Open as a report (Markdown)">
        <FileText size={13} />
      </button>
      <button
        class="tk-icon-btn tk-small"
        class:tk-on={editing}
        onclick={toggleEditing}
        disabled={!findView.canReport && !editing}
        title={editing ? 'Stop editing lines' : 'Edit lines in the results, then write them back'}
        aria-pressed={editing}
      >
        <Pencil size={12} />
      </button>
      <button class="tk-icon-btn tk-small" onclick={collapseAll} disabled={!findView.files.length} title="Collapse or expand all">
        <ListCollapse size={13} />
      </button>
      <button class="tk-icon-btn tk-small" onclick={moreMenu} title="More">
        <MoreHorizontal size={13} />
      </button>
    </span>
  </div>
  {#if findView.stats?.truncated}
    <div class="note">Not every match is listed: at most 500 per file and 20,000 in all.</div>
  {/if}
  {#if findView.edits.size}
    <div class="note notice" role="status">
      <span class="notice-text">{count(findView.edits.size, 'line', 'lines')} edited</span>
      <button class="link" onclick={applyEditsNow} disabled={busy}>Write</button>
      <button class="link quiet" onclick={() => findView.discardEdits()}>Discard</button>
    </div>
  {/if}
  {#if notice}
    <div class="note notice" role="status">
      <span class="notice-text">{notice.text}</span>
      {#if notice.undo && findView.lastReplace}<button class="link" onclick={undo}>Undo</button>{/if}
      {#if notice.again}<button class="link" onclick={() => { notice = null; runNow(); }}>Search again</button>{/if}
      <button class="link quiet" onclick={() => (notice = null)} aria-label="Dismiss"><X size={12} /></button>
    </div>
  {/if}

  <div
    class="results tk-scroll tk-side-list"
    bind:this={scroller}
    bind:clientHeight={viewH}
    onscroll={(e) => (scrollTop = (e.currentTarget as HTMLDivElement).scrollTop)}
    role="tree"
    aria-label="Matches"
  >
    <div class="spacer" style="height: {rows.length * ROW_H}px">
      <div class="window" style="transform: translateY({first * ROW_H}px)">
        {#each visible as r (r.key)}
          {#if r.kind === 'file'}
            {@const w = where(r.file.path)}
            <button
              class="row file tk-side-row"
              onclick={() => toggle(r.file.path)}
              ondblclick={() => onOpenFile(r.file.path)}
              oncontextmenu={(e) => fileMenu(e, r.file)}
              title={r.file.path}
              role="treeitem"
              aria-selected="false"
              aria-expanded={!collapsed.has(r.file.path)}
            >
              <span class="tk-chev" class:tk-open={!collapsed.has(r.file.path)}>›</span>
              {#if previewing}
                {@const st = fileState(r.file)}
                <span
                  class="cb {st}"
                  role="checkbox"
                  tabindex="-1"
                  aria-checked={st === 'on' ? 'true' : st === 'part' ? 'mixed' : 'false'}
                  aria-label="Include in Replace All"
                  title={isFixed(r.file) ? `${isWorkbook(r.file.path) ? 'An Excel file' : 'A large file'}: searched, not changed` : 'Include in Replace All'}
                  onclick={(e) => { e.stopPropagation(); if (!isFixed(r.file)) findView.toggleFile(r.file.path); }}
                  onkeydown={() => {}}
                ></span>
              {/if}
              <span class="name">{w.name}</span>
              <span class="dir">{w.dir}</span>
              {#if r.file.partial}<span class="tag" title={r.file.partial}>tail</span>{/if}
              {#if r.file.source === 'open'}<span class="tag open" title="Searched as open, unsaved edits included">open</span>{/if}
              <span class="tk-badge count">{fmt(r.file.total)}</span>
            </button>
          {:else if r.kind === 'hit' && editing && editable(r)}
            {@const k = `${r.file.path}\n${r.hit.line}`}
            <div class="row hit edit" class:changed={findView.edits.has(k)}>
              <span class="ln">{r.hit.line}</span>
              <input
                class="line-input"
                value={findView.edits.get(k)?.new ?? r.hit.text}
                oninput={(e) => findView.setEdit(r.file.path, r.hit.line, r.hit.text, (e.currentTarget as HTMLInputElement).value)}
                onkeydown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); void applyEditsNow(); } }}
                spellcheck="false"
                autocomplete="off"
                aria-label="Line {r.hit.line} of {where(r.file.path).name}"
              />
            </div>
          {:else if r.kind === 'hit'}
            {@const p = parts(r.hit)}
            <button
              class="row hit tk-side-row"
              class:off={previewing && r.off}
              onclick={() => onOpenPlace({ path: r.file.path, line: r.hit.line, col: r.hit.col, len: r.hit.len })}
              title={isWorkbook(r.file.path) ? where(r.file.path).name : `${where(r.file.path).name}:${r.hit.line}:${r.hit.col + 1}`}
              role="treeitem"
              aria-selected="false"
            >
              {#if previewing}
                <span
                  class="cb {r.off ? 'off' : 'on'}"
                  role="checkbox"
                  tabindex="-1"
                  aria-checked={!r.off}
                  aria-label="Include in Replace All"
                  onclick={(e) => {
                    e.stopPropagation();
                    if (!findView.excludedFiles.has(r.file.path) && !isFixed(r.file)) findView.toggleHit(r.file.path, r.hit.line, r.hit.col);
                  }}
                  onkeydown={() => {}}
                ></span>
              {/if}
              <!-- An Excel file's lines are the index's own: they are no row's number. -->
              <span class="ln">{isWorkbook(r.file.path) ? '' : r.hit.line}</span>
              {#if previewing && !r.off}
                <span class="text">{p[0]}<del>{p[1]}</del><ins>{previewOf(r.hit, r.n)}</ins>{p[2]}</span>
              {:else}
                <span class="text">{p[0]}<mark>{p[1]}</mark>{p[2]}</span>
              {/if}
            </button>
          {:else if r.kind === 'ctx'}
            <div class="row ctx"><span class="ln">{r.line}</span><span class="text">{r.text.trimStart()}</span></div>
          {:else if r.kind === 'gap'}
            <div class="row gap">⋯</div>
          {:else}
            <div class="row more">{fmt(r.file.total - r.file.hits.length)} more not listed — narrow the search</div>
          {/if}
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .fv {
    container-type: inline-size;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-divider);
  }
  .line { display: flex; align-items: center; gap: 4px; }
  .field {
    height: 22px;
    background: var(--bg-code);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding-right: 3px;
  }
  .field:focus-within { border-color: var(--accent, #007aff); }
  .field .input { height: 100%; border: none; background: none; }
  .input {
    flex: 1;
    min-width: 0;
    width: 100%;
    height: 22px;
    background: var(--bg-code);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    outline: none;
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    font-family: var(--font-system);
    padding: 0 7px;
  }
  .input:focus { border-color: var(--accent, #007aff); }
  .field .input:focus { border-color: transparent; }
  .input::placeholder { color: var(--text-secondary); opacity: 0.6; }
  .toggles { display: inline-flex; }

  .chips { display: flex; flex-wrap: wrap; gap: 4px; }
  .chip {
    height: 22px;
    font-size: 11px;
    padding: 0 8px;
    border-radius: 11px;
    border: 1px solid var(--border-subtle);
    background: none;
    color: var(--text-secondary);
    cursor: pointer;
  }
  .chip:hover { color: var(--text-primary); }
  .chip.on { background: var(--accent, #007aff); border-color: var(--accent, #007aff); color: #fff; }

  .fields > .input { flex: none; }
  .opts {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) auto 44px;
    gap: 6px;
    align-items: center;
    font-size: 11px;
    color: var(--text-secondary);
  }
  .opt { display: contents; }
  .opt > span { grid-column: 1; }
  .opt.second > span { grid-column: 3; }
  .opts .wide, .checks, .clear { grid-column: 2 / -1; }
  .opts .clear { justify-self: start; }
  .checks { display: flex; flex-wrap: wrap; gap: 6px 12px; }
  .check { display: inline-flex; align-items: center; gap: 6px; }
  .checks:not(:has(.check)) { display: none; }
  .opt select {
    width: 100%;
    min-width: 0;
    height: 22px;
    font-size: 11px;
    background: var(--bg-code);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }
  /* A narrow sidebar: Context has a line of its own. */
  @container (max-width: 219px) {
    .opt.second > span { grid-column: 1; }
    .opt select { grid-column: 2 / -1; }
  }

  /* theme-kit's progress bar, sliding while a Find runs (0.8.5 .tk-indeterminate, OCU-51), 2 px
     high under the search fields. */
  .progress { --tk-progress-height: 2px; border-radius: 0; flex-shrink: 0; }

  .summary {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px 2px 10px;
    min-height: 26px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    border-bottom: 1px solid var(--border-divider);
  }
  .summary.error .summary-text { color: var(--red, #ff3b30); }
  .summary-text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .actions { display: inline-flex; gap: 1px; }
  .note { padding: 4px 10px; font-size: 11px; color: var(--text-secondary); border-bottom: 1px solid var(--border-divider); }

  /* In the margin, where the lists have their chevrons; the field starts at 22 px as their icons do. */
  .twisty { width: 16px; margin: 0 -2px 0 -6px; height: 22px; flex-shrink: 0; display: inline-flex; align-items: center; justify-content: center; }
  .grow { flex: 1; min-width: 0; }
  .ab {
    min-width: 21px;
    height: 17px;
    padding: 0 3px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: none;
    color: var(--text-secondary);
    font: 600 10px/1 var(--font-mono);
    cursor: pointer;
    flex-shrink: 0;
  }
  .ab:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .ab.on {
    color: var(--text-primary);
    border-color: var(--accent, #007aff);
    background: color-mix(in srgb, var(--accent, #007aff) 18%, transparent);
  }
  .recipes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-divider);
  }
  .recipes select {
    height: 22px;
    font-size: 11px;
    background: var(--bg-code);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 3px;
    min-width: 0;
  }
  .recipe-text { height: auto; padding: 3px 7px; font-family: var(--font-mono); font-size: 11px; resize: vertical; min-height: 64px; }
  .recipe-errors { font-size: 11px; color: var(--red, #ff3b30); }
  .hint { font-size: 11px; color: var(--text-secondary); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hidden-file { display: none; }
  .link:disabled { opacity: 0.4; cursor: default; }
  .when {
    width: 100%;
    min-width: 0;
    height: 22px;
    font-size: 11px;
    background: var(--bg-code);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 0 7px;
  }
  .folder { gap: 6px; font-size: 11px; color: var(--text-secondary); }
  .folder-path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--font-mono); }
  .notice { display: flex; align-items: center; gap: 8px; color: var(--text-primary); }
  .notice-text { flex: 1; min-width: 0; }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent-line, #007aff);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
  }
  .link.quiet { color: var(--text-secondary); font-weight: 400; }

  .cb {
    width: 11px;
    height: 11px;
    border-radius: 3px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-code);
    flex-shrink: 0;
    display: inline-grid;
    place-items: center;
    cursor: pointer;
  }
  .cb.on, .cb.part { background: var(--accent, #007aff); border-color: var(--accent, #007aff); }
  .cb.on::after {
    content: "";
    width: 5px;
    height: 3px;
    border: solid var(--text-selected);
    border-width: 0 0 1.5px 1.5px;
    transform: rotate(-45deg) translate(1px, -1px);
  }
  .cb.part::after { content: ""; width: 5px; height: 1.5px; background: var(--text-selected); }
  .hit del { background: rgba(255, 59, 48, 0.16); color: var(--red, #ff3b30); text-decoration: line-through; border-radius: 2px; }
  .hit ins { background: rgba(52, 199, 89, 0.2); color: #1a7f37; text-decoration: none; border-radius: 2px; }
  :global(:root[data-theme="dark"]) .hit ins { color: #7ee2a0; }
  .row.hit.off .text { opacity: 0.5; }
  .row.hit.edit { cursor: text; }
  .line-input {
    flex: 1;
    min-width: 0;
    height: 18px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: none;
    color: var(--text-primary);
    font: 11px var(--font-mono);
    padding: 0 3px;
    outline: none;
  }
  .line-input:hover { border-color: var(--border-subtle); }
  .line-input:focus { border-color: var(--accent, #007aff); background: var(--bg-code); }
  .row.hit.edit.changed .line-input { background: rgba(255, 149, 0, 0.14); }

  .results { flex: 1; min-height: 0; padding: 6px 0; overflow-y: auto; overflow-x: hidden; }
  .spacer { position: relative; }
  .window { position: absolute; left: 0; right: 0; top: 0; }

  /* 22 px rows (ROW_H), 4 px in from the edges, as the family's sidebar rows; the clickable ones
     are .tk-side-row (hover, radius), on the grid of .tk-side-list: a file's name and the line
     numbers under it start where the other lists have their icons. */
  .row {
    height: 22px;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 4px;
    padding: 0 8px 0 18px;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-primary);
    font-family: var(--font-system);
    font-size: 12px;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    box-sizing: border-box;
  }
  button.row { cursor: pointer; }
  .row.file { font-weight: 500; }
  .name { flex-shrink: 0; }
  .dir { color: var(--text-secondary); font-weight: 400; font-size: 11px; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .count { margin-left: auto; }
  .tag {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    padding: 0 4px;
    border-radius: 3px;
    border: 1px solid currentColor;
    color: var(--orange, #ff9500);
    flex-shrink: 0;
  }
  .tag.open { color: var(--accent-line, #007aff); }

  .ln {
    flex-shrink: 0;
    min-width: 26px;
    text-align: right;
    font: 11px var(--font-mono);
    color: var(--text-secondary);
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-snippet);
  }
  .hit mark { background: #ffcc00; color: #1c1c1e; border-radius: 2px; }
  :global(:root[data-theme="dark"]) .hit mark { background: #805a00; color: #fff; }
  .row.ctx .text, .row.ctx .ln { opacity: 0.55; }
  .row.gap { color: var(--text-secondary); font-size: 11px; padding-left: 50px; }
  .row.more { color: var(--text-secondary); font-size: 11px; font-style: italic; }
</style>
