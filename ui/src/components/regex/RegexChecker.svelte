<script lang="ts">
  import { label as keyLabel } from '$lib/shortcuts';
  import { ChevronDown } from '$lib/icons';
  /**
   * The Regex Checker tab: one pattern, run by each chosen flavour's own
   * engine, side by side; where they disagree; what the pattern means; the
   * replacement in each flavour's syntax; the pattern as code.
   */
  import { untrack } from 'svelte';
  import { writeText } from '@tauri-apps/plugin-clipboard-manager';
  import { checkers, sourceOf, testOn, type CheckerView } from '$lib/regexcheck/store.svelte';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import {
    FLAVOURS, clipText, copyAsCode, explain, flavourById, replaceStyleOf, translateReplacement, verdict,
    type Flags, type FlavourId,
  } from '$lib/regexcheck/flavours';
  import { matrix, runCheck, summarize, type FlavourResult } from '$lib/regexcheck/engine';
  import { documents } from '$lib/documents.svelte';
  import { layout } from '$lib/layout.svelte';
  import { revealLine } from '$lib/reveal.svelte';
  import { toolHost } from '$lib/toolbox.svelte';
  import type { AppSettings } from '$lib/settings';

  interface Props {
    path: string;
    settings: AppSettings;
  }

  let { path, settings }: Props = $props();

  const session = $derived(checkers.sessions[path]);

  /** Longer texts are cut, in bytes, as the backend would. */
  const MAX_TEXT = 2 * 1024 * 1024;

  const sourcePath = $derived(session ? sourceOf(session) : null);
  // Remember the document in use, to go back to it from typed text.
  $effect(() => {
    const p = sourcePath;
    if (p && session && session.lastDoc !== p) untrack(() => { session!.lastDoc = p; });
  });
  $effect(() => {
    const p = sourcePath;
    if (p && !documents.docs[p]) untrack(() => documents.ensure(p));
  });
  const fullText = $derived(
    !session ? '' : sourcePath ? documents.docs[sourcePath]?.text ?? '' : session.source.kind === 'text' ? session.text : '',
  );
  const text = $derived(clipText(fullText, MAX_TEXT));
  const cut = $derived(text.length < fullText.length);
  const nameOf = (p: string) => p.split('/').pop() ?? p;
  const sourceName = $derived(sourcePath ? nameOf(sourcePath) : session?.source.kind === 'follow' ? 'the active tab' : 'typed text');

  /** What to test on: follow the active tab, an open document, or typed text. */
  function pickSource(e: MouseEvent) {
    if (!session) return;
    const s = session;
    const tick = (on: boolean, label: string) => `${on ? '✓ ' : '    '}${label}`;
    const open = [...new Set(layout.fileTabs.filter((t) => t.mode === 'source' && !t.path.startsWith('kairo:')).map((t) => t.path))];
    if (s.lastDoc && !open.includes(s.lastDoc)) open.push(s.lastDoc);
    const entries: MenuEntry[] = [
      {
        label: tick(s.source.kind === 'follow', `Follow Active Tab${checkers.lastEditor ? ` (now ${nameOf(checkers.lastEditor)})` : ''}`),
        action: () => { s.source = { kind: 'follow' }; },
      },
      'separator',
      ...open.map((p): MenuEntry => ({
        label: tick(s.source.kind === 'doc' && s.source.path === p, `${nameOf(p)}${p.startsWith('/') ? `  —  ${p.split('/').slice(-3, -1).join('/')}` : ''}`),
        action: () => testOn(path, p),
      })),
      'separator',
      {
        label: tick(s.source.kind === 'text', 'Typed Text'),
        action: () => {
          if (s.source.kind !== 'text' && !s.text) s.text = text.slice(0, 20000);
          s.source = { kind: 'text' };
        },
      },
      { label: 'Drop a file on this panel to test on it', enabled: false, action: () => {} },
    ];
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void showContextMenu(entries, { x: r.left, y: r.bottom + 4 });
  }

  // ── Running ────────────────────────────────────────────────────────────────

  let results = $state<FlavourResult[]>([]);
  let running = $state(false);
  let seq = 0;

  $effect(() => {
    const s = session;
    if (!s) return;
    const req = {
      pattern: s.pattern,
      flags: { ...s.flags },
      flavours: [...s.flavours],
      replace: s.view === 'replace' && s.replace ? s.replace : null,
      text,
      paths: { ...(settings.regexPaths ?? {}) },
    };
    if (!req.pattern) {
      results = [];
      return;
    }
    const mine = ++seq;
    const t = setTimeout(async () => {
      running = true;
      const out = await runCheck(req, (early) => { if (mine === seq) results = early; });
      if (mine === seq) {
        results = out;
        running = false;
      }
    }, 250);
    return () => clearTimeout(t);
  });

  const summary = $derived(summarize(results));
  const expected = $derived(session ? verdict(session.pattern, session.flavours) : {});
  const rows = $derived(session?.view === 'differences' ? matrix(results, text) : []);
  const ran = $derived(results.filter((r) => r.outcome.kind === 'matched'));
  const explained = $derived(session?.view === 'explain' ? explain(session.pattern, session.flavours) : []);
  const code = $derived(session?.view === 'code' ? copyAsCode(session.pattern, session.flags) : []);

  // ── Actions ────────────────────────────────────────────────────────────────

  function toggleFlavour(id: FlavourId) {
    if (!session) return;
    const on = session.flavours.includes(id);
    const next = on ? session.flavours.filter((f) => f !== id) : FLAVOURS.map((f) => f.id).filter((f) => f === id || session.flavours.includes(f));
    if (!next.length) return;
    session.flavours = next;
    toolHost.updateSettings?.({ regexFlavours: next });
  }

  function toggleFlag(f: keyof Flags) {
    if (session) session.flags[f] = !session.flags[f];
  }

  function setView(v: CheckerView) {
    if (session) session.view = v;
  }

  /** Line (from 1) and column (UTF-16, from 0) of an offset in the text. */
  function lineCol(offset: number): { line: number; col: number } {
    let line = 1;
    let last = -1;
    for (let i = text.indexOf('\n'); i >= 0 && i < offset; i = text.indexOf('\n', i + 1)) {
      line++;
      last = i;
    }
    return { line, col: offset - last - 1 };
  }

  function reveal(start: number, end: number) {
    const p = sourcePath;
    if (!p) return;
    const { line, col } = lineCol(start);
    for (const pane of layout.panes) {
      const tab = pane.tabs.find((t) => t.path === p && t.mode === 'source');
      if (tab) {
        layout.selectTab(pane.id, tab.id);
        layout.setActivePane(pane.id);
        revealLine.request(p, line, col, end - start);
        return;
      }
    }
    // Not open in any column: open it beside the checker.
    layout.openBeside(p);
    revealLine.request(p, line, col, end - start);
  }

  let copied = $state<string | null>(null);
  async function copy(textToCopy: string, key: string) {
    try {
      await writeText(textToCopy);
      copied = key;
      setTimeout(() => { if (copied === key) copied = null; }, 1200);
    } catch {
      // nothing to do: the clipboard refused
    }
  }

  // ── Display helpers ────────────────────────────────────────────────────────

  function status(r: FlavourResult): { text: string; tone: 'ok' | 'bad' | 'warn' | 'na' } {
    switch (r.outcome.kind) {
      case 'matched': return { text: r.total ? `${r.total}${r.more ? '+' : ''} match${r.total === 1 ? '' : 'es'}` : 'no match', tone: 'ok' };
      case 'rejected': return { text: 'rejected', tone: 'bad' };
      case 'stopped': return { text: 'stopped', tone: 'warn' };
      case 'notInstalled': return { text: 'not available', tone: 'na' };
      case 'failed': return { text: 'failed', tone: 'bad' };
    }
  }

  const show = (s: string) => (s.length > 80 ? s.slice(0, 79) + '…' : s).replace(/\n/g, '↵').replace(/\t/g, '⇥');
  const ms = (us: number) => (us < 1000 ? `${(us / 1000).toFixed(2)} ms` : `${Math.round(us / 1000)} ms`);

  /** Changed lines of a replacement, for the preview. */
  function changes(before: string, after: string, max = 6): { from: string; to: string }[] {
    const a = before.split('\n');
    const b = after.split('\n');
    if (a.length !== b.length) return [{ from: show(before.slice(0, 200)), to: show(after.slice(0, 200)) }];
    const out: { from: string; to: string }[] = [];
    for (let i = 0; i < a.length && out.length < max; i++) if (a[i] !== b[i]) out.push({ from: a[i], to: b[i] });
    return out;
  }

  const FLAG_KEYS: (keyof Flags)[] = ['i', 'm', 's', 'x', 'u'];
  const FLAG_TITLES: Record<keyof Flags, string> = {
    i: 'Ignore case',
    m: '^ and $ at each line',
    s: '. matches a line break too',
    x: 'Spaces and # comments in the pattern are ignored',
    u: 'Unicode mode (JavaScript u; PCRE2 UCP; Java Unicode classes; ICU Unicode words)',
  };

  const VIEWS: { id: CheckerView; label: string }[] = [
    { id: 'results', label: 'Results' },
    { id: 'differences', label: 'Differences' },
    { id: 'explain', label: 'Explain' },
    { id: 'replace', label: 'Replace' },
    { id: 'code', label: 'Copy as Code' },
  ];
</script>

{#if !session}
  <div class="gone">This Regex Checker was closed. Open a new one from the Tools palette ({keyLabel('tools')}).</div>
{:else}
  <div class="checker">
    <div class="bar">
      <div class="row">
        <label class="lab" for="rc-pattern-{path}">Pattern</label>
        <div class="field">
          <span class="delim">/</span>
          <input
            id="rc-pattern-{path}"
            class="pat"
            bind:value={session.pattern}
            spellcheck="false"
            autocomplete="off"
            placeholder="(?<=user_id=)(\d+)"
          />
          <span class="delim">/</span>
        </div>
        {#each FLAG_KEYS as f (f)}
          <button
            class="flag"
            class:on={session.flags[f]}
            onclick={() => toggleFlag(f)}
            title={FLAG_TITLES[f]}
          >{f}</button>
        {/each}
        {#if running}<span class="spin" title="Checking…">●</span>{/if}
      </div>
      <div class="row wrap">
        <span class="lab">Flavours</span>
        {#each FLAVOURS as f (f.id)}
          <button
            class="chip"
            class:on={session.flavours.includes(f.id)}
            onclick={() => toggleFlavour(f.id)}
            title="{f.label}: {f.stands}{f.approx ? ` (${f.approx})` : ''}"
          >{f.label}{#if f.approx}<span class="m">≈</span>{/if}</button>
        {/each}
      </div>
      <div class="row">
        <span class="lab">Test on</span>
        <button class="chip on pick" onclick={pickSource} title={sourcePath ?? 'Choose what to test on'}>
          {#if session.source.kind === 'follow'}<span class="m">Active tab:</span>{/if}
          {session.source.kind === 'text' ? 'Typed text' : sourceName}{cut ? ' (first 2 MB)' : ''}
          <span class="caret"><ChevronDown size={12} /></span>
        </button>
        {#if session.source.kind === 'text' && session.lastDoc}
          <button class="chip" onclick={() => testOn(path, session.lastDoc!)} title={session.lastDoc}>Back to {nameOf(session.lastDoc)}</button>
        {/if}
      </div>
      {#if session.source.kind === 'text'}
        <textarea class="sample" bind:value={session.text} spellcheck="false" rows="4" aria-label="Text to test on"></textarea>
      {/if}
      {#if session.view === 'replace'}
        <div class="row">
          <label class="lab" for="rc-replace-{path}">Replace</label>
          <div class="field"><input id="rc-replace-{path}" class="pat" bind:value={session.replace} spellcheck="false" placeholder="$1, $<name>, $& (as in JavaScript)" /></div>
        </div>
      {/if}
    </div>

    <div class="views" role="tablist">
      {#each VIEWS as v (v.id)}
        <button role="tab" aria-selected={session.view === v.id} class:on={session.view === v.id} onclick={() => setView(v.id)}>{v.label}</button>
      {/each}
    </div>

    {#if session.pattern && results.length}
      <div class="banner" class:agree={summary.agree}>
        <b>{summary.agree ? 'They agree.' : 'They disagree.'}</b>
        <span>{summary.lines.join(' ')}</span>
      </div>
    {/if}

    <div class="body">
      {#if !session.pattern}
        <p class="empty">Type a pattern. Each flavour you pick runs it with its own engine, on {sourceName}.</p>
      {:else if session.view === 'results'}
        <div class="cols">
          {#each session.flavours as id (id)}
            {@const f = flavourById(id)!}
            {@const r = results.find((x) => x.flavour === id)}
            {@const exp = expected[id]}
            <div class="col">
              <div class="ch">
                <b>{f.label}</b>
                {#if r}
                  {@const st = status(r)}
                  <span class="st {st.tone}">{st.text}</span>
                {/if}
              </div>
              <div class="ver">{r?.version || f.stands}{f.approx ? ` · ${f.approx}` : ''}</div>
              {#if exp && exp.support !== 'y' && (!r || r.outcome.kind === 'matched')}
                <div class="hint {exp.support === 'n' ? 'bad' : 'warn'}">{exp.why.join(' · ')}</div>
              {/if}
              {#if r}
                {#if r.outcome.kind === 'matched'}
                  <div class="ml">
                    {#each r.matches.slice(0, 200) as m, i (i)}
                      {@const lc = lineCol(m.span.start)}
                      <button class="mm" onclick={() => reveal(m.span.start, m.span.end)} disabled={!sourcePath} title={sourcePath ? `Go to line ${lc.line}` : ''}>
                        <span class="pos">{lc.line}:{lc.col + 1}</span>
                        <span class="txt">{show(text.slice(m.span.start, m.span.end)) || '(empty)'}</span>
                        {#each m.groups.filter((g) => g.span) as g (g.index)}
                          <span class="g">{g.name ?? g.index}={show(text.slice(g.span!.start, g.span!.end))}</span>
                        {/each}
                      </button>
                    {/each}
                    {#if r.matches.length > 200 || r.more}<span class="note">…{r.total}{r.more ? '+' : ''} in all</span>{/if}
                  </div>
                  <div class="note t">{ms(r.elapsedUs)}</div>
                {:else if r.outcome.kind === 'rejected'}
                  {@const o = r.outcome}
                  <pre class="err">{o.message}{#if o.at !== null}

{session.pattern}
{' '.repeat(Math.max(0, o.at))}^{/if}</pre>
                {:else if r.outcome.kind === 'stopped'}
                  <div class="note">{r.outcome.reason}. Nested repeats like <code>(a+)+</code> make backtracking engines try every way to split the text.</div>
                {:else if r.outcome.kind === 'notInstalled'}
                  <div class="note">{r.outcome.hint}</div>
                {:else}
                  <pre class="err">{r.outcome.message}</pre>
                {/if}
              {:else}
                <div class="note">Checking…</div>
              {/if}
            </div>
          {/each}
        </div>
      {:else if session.view === 'differences'}
        {#if !rows.length}
          <p class="empty">{ran.length ? 'No matches anywhere.' : 'No flavour ran the pattern.'}</p>
        {:else}
          <div class="mxwrap">
            <table class="mx">
              <thead>
                <tr><th>Match</th>{#each ran as r (r.flavour)}<th>{flavourById(r.flavour)?.label}</th>{/each}</tr>
              </thead>
              <tbody>
                {#each rows as row (row.span.start + ':' + row.span.end)}
                  <tr class:split={row.split}>
                    <td><button class="link" onclick={() => reveal(row.span.start, row.span.end)} disabled={!sourcePath}>{show(row.text) || '(empty)'}</button> <span class="pos">{lineCol(row.span.start).line}</span></td>
                    {#each ran as r (r.flavour)}<td class:yes={row.has[r.flavour]}>{row.has[r.flavour] ? '✓' : '–'}</td>{/each}
                  </tr>
                {/each}
                <tr class="sum"><td>Matches</td>{#each ran as r (r.flavour)}<td>{r.total}{r.more ? '+' : ''}</td>{/each}</tr>
              </tbody>
            </table>
          </div>
          <p class="note pad">Tinted rows are matches only some flavours make. Flavours that rejected the pattern aren’t listed.</p>
        {/if}
      {:else if session.view === 'explain'}
        <div class="ex">
          {#each explained as row, i (i)}
            <div class="exr" style="padding-left: {12 + row.depth * 16}px">
              <code class="p">{row.text}</code>
              <span class="d">{row.means}</span>
              <span class="fx">
                {#each row.notes as n, k (k)}<span class="tag {n.kind}">{n.text}</span>{/each}
              </span>
            </div>
          {/each}
          <p class="note pad">From a table of what each flavour accepts. The engines in Results have the last word.</p>
        </div>
      {:else if session.view === 'replace'}
        {#if !session.replace}
          <p class="empty">Write the replacement once, as in JavaScript: <code>$1</code>, <code>$&lt;name&gt;</code>, <code>$&amp;</code>. Each flavour gets its own spelling of it.</p>
        {:else}
          <div class="rep">
            {#each session.flavours as id (id)}
              {@const f = flavourById(id)!}
              {@const tr = translateReplacement(session.replace, replaceStyleOf(id))}
              {@const r = results.find((x) => x.flavour === id)}
              <div class="reprow">
                <b>{f.label}</b>
                <code class="tpl">{tr.text || '(empty)'}</code>
                <span class="res">
                  {#if tr.problem}<span class="tag diff">{tr.problem}</span>{/if}
                  {#if r?.replaced !== null && r?.replaced !== undefined}
                    {#each changes(text, r.replaced) as c, k (k)}
                      <span class="chg"><s>{show(c.from)}</s> → {show(c.to)}</span>
                    {:else}
                      <span class="note">no change</span>
                    {/each}
                  {:else if r && r.outcome.kind !== 'matched'}
                    <span class="note">{status(r).text}</span>
                  {/if}
                </span>
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        <div class="code">
          {#each code as c (c.language)}
            <div class="coderow">
              <span class="lang">{c.language}</span>
              <code class="snippet">{c.code}</code>
              <span class="act">
                {#if c.warning}<span class="tag diff">{c.warning}</span>{/if}
                <button class="btn" onclick={() => copy(c.code, c.language)}>{copied === c.language ? 'Copied' : 'Copy'}</button>
              </span>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .checker { display: flex; flex-direction: column; height: 100%; min-height: 0; font-size: var(--font-size-sm); color: var(--text-primary); }
  .gone, .empty { padding: 24px; color: var(--text-secondary); }
  .bar { display: flex; flex-direction: column; gap: 7px; padding: 10px 12px; border-bottom: 1px solid var(--border-divider); background: var(--bg-toolbar); }
  .row { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .row.wrap { flex-wrap: wrap; }
  .lab { width: 62px; flex-shrink: 0; color: var(--text-secondary); font-size: var(--font-size-xs); }
  .field { flex: 1; min-width: 0; display: flex; align-items: center; gap: 4px; padding: 2px 8px; border-radius: 6px; background: var(--bg-code); border: 1px solid var(--border-subtle); }
  .field:focus-within { border-color: var(--accent); }
  .delim { color: var(--text-secondary); font-family: var(--font-mono); }
  .pat { flex: 1; min-width: 0; border: none; background: none; color: var(--text-primary); font: var(--font-size-md) var(--font-mono); padding: 3px 0; outline: none; }
  .flag { font: 500 11px/1 var(--font-mono); padding: 4px 6px; border-radius: 5px; border: 1px solid var(--border-subtle); background: none; color: var(--text-secondary); cursor: pointer; }
  .flag.on { background: var(--accent); border-color: transparent; color: var(--text-selected); }
  .spin { color: var(--accent-line); font-size: 10px; }
  .chip { font-size: var(--font-size-xs); padding: 3px 8px; border-radius: 99px; border: 1px solid var(--border-subtle); background: none; color: var(--text-secondary); cursor: pointer; white-space: nowrap; }
  .chip.on { background: var(--bg-item-hover); color: var(--text-primary); border-color: transparent; }
  .chip .m { margin-left: 3px; font-size: 10px; color: var(--text-secondary); }
  .chip.pick .m { margin: 0 3px 0 0; }
  .chip .caret { margin-left: 4px; font-size: 10px; color: var(--text-secondary); }
  .sample { width: 100%; resize: vertical; font: var(--font-size-sm) var(--font-mono); padding: 6px 8px; border-radius: 6px; border: 1px solid var(--border-subtle); background: var(--bg-code); color: var(--text-primary); }
  .views { display: flex; gap: 2px; padding: 0 8px; border-bottom: 1px solid var(--border-divider); }
  .views button { padding: 7px 10px; border: none; background: none; color: var(--text-secondary); font: inherit; font-size: var(--font-size-xs); cursor: pointer; border-bottom: 2px solid transparent; }
  .views button.on { color: var(--text-primary); border-bottom-color: var(--accent); }
  .banner { display: flex; gap: 8px; padding: 7px 12px; border-bottom: 1px solid var(--border-divider); background: rgba(255, 149, 0, 0.1); font-size: var(--font-size-xs); }
  .banner b { color: var(--orange); white-space: nowrap; }
  .banner.agree { background: rgba(52, 199, 89, 0.1); }
  .banner.agree b { color: var(--green); }
  .body { flex: 1; min-height: 0; overflow: auto; }
  .cols { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); }
  .col { border-right: 1px solid var(--border-divider); border-bottom: 1px solid var(--border-divider); min-width: 0; display: flex; flex-direction: column; }
  .ch { display: flex; align-items: center; gap: 6px; padding: 8px 10px 2px; }
  .ch b { font-size: var(--font-size-sm); }
  .st { margin-left: auto; font: 600 11px/1 var(--font-system); padding: 3px 6px; border-radius: 4px; white-space: nowrap; }
  .st.ok { background: rgba(52, 199, 89, 0.16); color: var(--green); }
  .st.bad { background: rgba(255, 59, 48, 0.14); color: var(--red); }
  .st.warn { background: rgba(255, 149, 0, 0.16); color: var(--orange); }
  .st.na { background: var(--bg-item-hover); color: var(--text-secondary); }
  .ver { padding: 0 10px 6px; font-size: 11px; color: var(--text-secondary); }
  .hint { margin: 0 10px 6px; font-size: 11px; padding: 3px 6px; border-radius: 4px; }
  .hint.bad { background: rgba(255, 59, 48, 0.08); color: var(--red); }
  .hint.warn { background: rgba(255, 149, 0, 0.1); color: var(--orange); }
  .ml { display: flex; flex-direction: column; padding: 0 4px 6px; max-height: 320px; overflow: auto; }
  .mm { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; padding: 2px 6px; border: none; background: none; color: inherit; font: var(--font-size-xs) var(--font-mono); text-align: left; border-radius: 4px; cursor: pointer; }
  .mm:hover:not(:disabled) { background: var(--bg-item-hover); }
  .mm:disabled { cursor: default; }
  .pos { color: var(--text-secondary); font-variant-numeric: tabular-nums; min-width: 40px; }
  .txt { word-break: break-all; }
  .g { color: var(--hl-type, var(--accent)); word-break: break-all; }
  .note { padding: 0 10px 8px; color: var(--text-secondary); font-size: 11px; }
  .note.pad { padding: 8px 12px; }
  .t { font-variant-numeric: tabular-nums; margin-top: auto; }
  .err { margin: 0 10px 10px; padding: 6px 8px; border-radius: 5px; background: rgba(255, 59, 48, 0.08); color: var(--red); font: 11px/1.45 var(--font-mono); white-space: pre-wrap; word-break: break-word; }
  .mxwrap { overflow: auto; }
  .mx { border-collapse: collapse; width: 100%; font-size: var(--font-size-xs); }
  .mx th, .mx td { padding: 4px 8px; border-bottom: 1px solid var(--border-divider); text-align: center; white-space: nowrap; }
  .mx th { color: var(--text-secondary); font-weight: 600; position: sticky; top: 0; background: var(--bg-panel); }
  .mx td:first-child, .mx th:first-child { text-align: left; font-family: var(--font-mono); }
  .mx td.yes { color: var(--green); font-weight: 700; }
  .mx tr.split td { background: rgba(255, 149, 0, 0.07); }
  .mx tr.sum td { font-weight: 600; border-bottom: none; }
  .link { border: none; background: none; color: inherit; font: inherit; cursor: pointer; padding: 0; }
  .link:hover:not(:disabled) { text-decoration: underline; }
  .ex { display: flex; flex-direction: column; }
  .exr { display: grid; grid-template-columns: minmax(120px, 220px) 1fr auto; gap: 12px; align-items: baseline; padding: 5px 12px; border-bottom: 1px solid var(--border-divider); }
  .exr .p { font-family: var(--font-mono); word-break: break-all; }
  .fx { display: flex; flex-wrap: wrap; gap: 4px; justify-content: flex-end; }
  .tag { font-size: 10px; padding: 2px 5px; border-radius: 4px; white-space: nowrap; }
  .tag.no { background: rgba(255, 59, 48, 0.12); color: var(--red); }
  .tag.diff { background: rgba(255, 149, 0, 0.15); color: var(--orange); white-space: normal; }
  .rep, .code { display: flex; flex-direction: column; }
  .reprow, .coderow { display: grid; grid-template-columns: 130px minmax(120px, 260px) 1fr; gap: 12px; align-items: baseline; padding: 6px 12px; border-bottom: 1px solid var(--border-divider); }
  .coderow { grid-template-columns: 120px 1fr auto; }
  .tpl, .snippet { font: var(--font-size-xs) var(--font-mono); word-break: break-all; }
  .res { display: flex; flex-direction: column; gap: 2px; font: var(--font-size-xs) var(--font-mono); min-width: 0; }
  .chg s { color: var(--text-secondary); }
  .act { display: flex; gap: 6px; align-items: center; }
  .btn { font-size: var(--font-size-xs); padding: 3px 9px; border-radius: 5px; border: 1px solid var(--border-subtle); background: var(--bg-item-hover); color: var(--text-primary); cursor: pointer; }
  .lang { color: var(--text-secondary); font-size: var(--font-size-xs); }
  code { font-family: var(--font-mono); }
  .flag:focus-visible, .chip:focus-visible, .views button:focus-visible, .mm:focus-visible, .btn:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
</style>
