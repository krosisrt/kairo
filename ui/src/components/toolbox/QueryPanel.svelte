<script lang="ts">
  /**
   * A query typed against the document: a JSONPath over its JSON, or a regex
   * over its text. Results update as you type; a regex match jumps to its
   * line; either can open its results in a new tab.
   */
  import { queryJson, JsonPathError } from '$lib/tools/jsonpath';
  import { parseExact, stringifyExact, twiceNote } from '$lib/tools/exactJson';
  import type { RegexResult } from '$lib/tools/regex';
  import { runRegex } from '$lib/tools/regexRun';

  interface Props {
    mode: 'jsonpath' | 'regex';
    /** The text queried (the selection, or the whole document). */
    source: string;
    /** "the selection" or the file name, for the header. */
    sourceLabel: string;
    tabSize: number;
    onJump?: (line: number, col: number, len: number) => void;
    onOpenDoc: (name: string, text: string, note: string) => void;
    /** Regex only: open the pattern in the Regex Checker (every flavour). */
    onCheckAll?: (pattern: string) => void;
  }

  let { mode, source, sourceLabel, tabSize, onJump, onOpenDoc, onCheckAll }: Props = $props();

  let query = $state('');
  let flags = $state({ i: false, m: true, s: false });

  const parsed = $derived.by((): { value: unknown; twice: string[] } | { error: string } => {
    if (mode !== 'jsonpath') return { value: null, twice: [] };
    try {
      return parseExact(source);
    } catch {
      return { error: `${sourceLabel} is not valid JSON` };
    }
  });

  const jsonResult = $derived.by((): { values: unknown[] } | { error: string } | null => {
    if (mode !== 'jsonpath' || !query.trim()) return null;
    if ('error' in parsed) return parsed;
    try {
      return { values: queryJson(parsed.value, query) };
    } catch (e) {
      return { error: e instanceof JsonPathError ? e.message : String(e) };
    }
  });

  const flagStr = $derived((flags.i ? 'i' : '') + (flags.m ? 'm' : '') + (flags.s ? 's' : ''));
  /** Null until the first answer; while the next is looked for, the last one stays. */
  let regexResult = $state.raw<RegexResult | null>(null);
  $effect(() => {
    if (mode !== 'regex' || !query) { regexResult = null; return; }
    const ask = { pattern: query, input: source, flags: flagStr, limit: 300 };
    let stop = () => {};
    const timer = setTimeout(() => {
      const run = runRegex(ask);
      stop = run.stop;
      void run.result.then((r) => { regexResult = r; });
    }, 80);
    return () => { clearTimeout(timer); stop(); };
  });

  const show = (v: unknown) => (typeof v === 'string' ? v : stringifyExact(v));

  function openJson() {
    if (!jsonResult || 'error' in jsonResult) return;
    const v = jsonResult.values.length === 1 ? jsonResult.values[0] : jsonResult.values;
    onOpenDoc('query.json', stringifyExact(v, tabSize || 2) + '\n', `JSONPath ${query} on ${sourceLabel} · ${jsonResult.values.length} result${jsonResult.values.length === 1 ? '' : 's'}${'error' in parsed ? '' : twiceNote(parsed.twice)}`);
  }

  async function openRegex() {
    if (!regexResult || regexResult.error) return;
    const [pattern, fl] = [query, flagStr];
    const all = await runRegex({ pattern, input: source, flags: fl, limit: 100_000 }).result;
    if (all.error && !all.matches.length) { regexResult = all; return; }
    const lines = all.matches.map((m) => {
      const groups = m.groups.filter((g) => g.value !== undefined).map((g) => `${g.name}=${g.value}`).join('  ');
      return `${m.line}:${m.col + 1}\t${m.text}${groups ? `\t${groups}` : ''}`;
    });
    onOpenDoc('matches.tsv', lines.join('\n') + '\n', `/${pattern}/${fl} on ${sourceLabel} · ${all.total} match${all.total === 1 ? '' : 'es'}`);
  }
</script>

<div class="query">
  <div class="head">
    <span class="title">{mode === 'jsonpath' ? 'JSON Path' : 'Regex Tester'}</span>
    <span class="src">on {sourceLabel}</span>
  </div>
  <div class="field">
    <input
      bind:value={query}
      spellcheck="false"
      autocomplete="off"
      placeholder={mode === 'jsonpath' ? '$.items[*].id' : '(?<level>WARN|ERROR) (\\w+)'}
      aria-label={mode === 'jsonpath' ? 'JSONPath expression' : 'Regular expression'}
    />
    {#if mode === 'regex'}
      <div class="flags">
        <label title="Ignore case"><input type="checkbox" bind:checked={flags.i} /> i</label>
        <label title="^ and $ match at each line"><input type="checkbox" bind:checked={flags.m} /> m</label>
        <label title=". matches newlines"><input type="checkbox" bind:checked={flags.s} /> s</label>
      </div>
    {/if}
  </div>

  <div class="results">
    {#if mode === 'jsonpath'}
      {#if !jsonResult}
        <div class="hint">
          {'error' in parsed ? parsed.error : 'Type a path: $.key, [0], [-1], [*], ..key (anywhere), [0:2], [\'a\',\'b\']'}
        </div>
      {:else if 'error' in jsonResult}
        <div class="error">{jsonResult.error}</div>
      {:else if !jsonResult.values.length}
        <div class="hint">No match</div>
      {:else}
        {#each jsonResult.values.slice(0, 200) as v, i (i)}
          <div class="row"><span class="n">{i + 1}</span><span class="v">{show(v)}</span></div>
        {/each}
      {/if}
    {:else}
      {#if !regexResult}
        <div class="hint">Type a pattern; /pattern/flags works too. Matches show with their groups.</div>
      {:else if regexResult.error && !regexResult.matches.length}
        <div class="error">{regexResult.error}</div>
      {:else if !regexResult.total}
        <div class="hint">No match</div>
      {:else}
        {#each regexResult.matches.slice(0, 200) as m, i (i)}
          <button class="row link" onclick={() => onJump?.(m.line, m.col, m.text.length)} title="Go to line {m.line}">
            <span class="n">{m.line}:{m.col + 1}</span>
            <span class="v">{m.text}</span>
            {#if m.groups.length}
              <span class="g">{m.groups.filter((g) => g.value !== undefined).map((g) => `${g.name}=${g.value}`).join('  ')}</span>
            {/if}
          </button>
        {/each}
        {#if regexResult.error}<div class="error">{regexResult.error}</div>{/if}
      {/if}
    {/if}
  </div>

  <div class="foot">
    <span class="count">
      {#if mode === 'jsonpath' && jsonResult && !('error' in jsonResult)}{jsonResult.values.length} result{jsonResult.values.length === 1 ? '' : 's'}{/if}
      {#if mode === 'regex' && regexResult?.total}{regexResult.total}{regexResult.more ? '+' : ''} match{regexResult.total === 1 ? '' : 'es'}{/if}
    </span>
    {#if mode === 'regex' && onCheckAll}
      <button class="btn ghost" disabled={!query} onclick={() => onCheckAll(query)} title="JavaScript, Python, PCRE2, Java, .NET, macOS, Linux, PostgreSQL…">Check in All Flavours</button>
    {/if}
    <button
      class="btn"
      disabled={mode === 'jsonpath' ? !jsonResult || 'error' in jsonResult || !jsonResult.values.length : !regexResult?.total}
      onclick={mode === 'jsonpath' ? openJson : openRegex}
    >Open in New Tab</button>
  </div>
</div>

<style>
  .query { display: flex; flex-direction: column; }
  .head { display: flex; align-items: baseline; gap: 8px; padding: 9px 12px 4px; }
  .title { font-weight: 600; font-size: var(--font-size-md); }
  .src { color: var(--text-secondary); font-size: var(--font-size-xs); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .field { display: flex; gap: 8px; align-items: center; padding: 4px 12px 8px; border-bottom: 1px solid var(--border-divider); }
  .field input:not([type]) {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    border: 1px solid var(--border-divider);
    border-radius: 5px;
    background: rgba(0, 0, 0, 0.2);
    color: var(--text-primary);
    font: var(--font-size-sm) var(--font-mono);
    outline: none;
  }
  :global(:root[data-theme="light"]) .field input:not([type]) { background: rgba(255, 255, 255, 0.8); }
  .field input:not([type]):focus { border-color: var(--accent); }
  .flags { display: flex; gap: 8px; font: var(--font-size-xs) var(--font-mono); color: var(--text-secondary); }
  .flags label { display: inline-flex; gap: 3px; align-items: center; cursor: pointer; }
  .flags input { margin: 0; }
  .results { max-height: 280px; overflow: auto; padding: 4px 0; }
  .row {
    display: grid;
    grid-template-columns: 54px minmax(0, 1fr) auto;
    gap: 8px;
    width: 100%;
    padding: 2px 12px;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .row.link { cursor: pointer; }
  .row.link:hover { background: var(--bg-item-hover); }
  .n { color: var(--text-secondary); font: var(--font-size-xs) var(--font-mono); font-variant-numeric: tabular-nums; }
  .v { font: var(--font-size-xs) var(--font-mono); white-space: pre-wrap; word-break: break-all; }
  .g { color: var(--text-secondary); font: 11px var(--font-mono); max-width: 140px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint, .error { padding: 6px 12px; font-size: var(--font-size-xs); color: var(--text-secondary); }
  .error { color: var(--red); }
  .foot { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-top: 1px solid var(--border-divider); }
  .count { flex: 1; color: var(--text-secondary); font-size: var(--font-size-xs); }
  .btn {
    padding: 4px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-selected);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;
  }
  .btn:disabled { background: var(--bg-item-hover); color: var(--text-secondary); cursor: default; }
  .btn.ghost { background: none; color: var(--text-primary); }
</style>
