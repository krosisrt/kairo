<script lang="ts">
  import { isMac, label as keyLabel } from '$lib/shortcuts';
  /**
   * Settings › Tools: value hints, and which tools have a button in the
   * document toolbar. Everything else about the toolbox needs no setting.
   */
  import { onMount } from 'svelte';
  import type { AppSettings } from '$lib/settings';
  import { detectEngines, type Detected } from '$lib/regexcheck/engine';
  import { TOOLS, TRANSFORM_GROUPS, CONVERT_GROUPS } from '$lib/tools/tools';
  import { listTerminals, type TerminalInfo } from '$lib/tauri';

  interface Props {
    draft: AppSettings;
  }
  let { draft = $bindable() }: Props = $props();

  const MAX_PINNED = 12;

  // The Regex Checker: what it found for the engines that run as programs.
  let detected = $state<Detected[] | null>(null);
  let scanError = $state<string | null>(null);
  async function rescan() {
    detected = null;
    scanError = null;
    detected = await detectEngines({ ...(draft.regexPaths ?? {}) }).catch((e) => {
      scanError = String(e);
      return [];
    });
  }
  onMount(rescan);

  // Run Selection in Terminal: the terminals installed (the chosen one stays listed even if it isn't).
  let terminals = $state<TerminalInfo[]>([]);
  onMount(() => { listTerminals().then((t) => { terminals = t; }).catch(() => {}); });
  const shownTerminals = $derived(terminals.filter((t) => t.installed || t.id === draft.runIn));
  const chosenTerminal = $derived(terminals.find((t) => t.id === draft.runIn));
  const LANG_NAMES: Record<string, string> = { perl: 'Perl', java: 'Java', dotnet: 'Windows / .NET' };
  function setPath(engine: string, value: string) {
    const next = { ...(draft.regexPaths ?? {}) };
    if (value.trim()) next[engine] = value.trim();
    else delete next[engine];
    draft.regexPaths = next;
  }
  const groups = [...TRANSFORM_GROUPS, ...CONVERT_GROUPS];

  function setPinned(id: string, on: boolean) {
    const list = draft.pinnedTools.filter((x) => x !== id);
    draft.pinnedTools = on ? [...list, id].slice(0, MAX_PINNED) : list;
  }
</script>

<div class="tab-content">
  <section>
    <h3 class="section-title">Value hints</h3>
    <div class="section-body">
      <div class="setting-row span-full">
        <span class="setting-label">Show hints</span>
        <div class="input-row left">
          <select class="select-input" bind:value={draft.valueHints}>
            <option value="off">Off</option>
            <option value="logs">In log files</option>
            <option value="everywhere">Everywhere</option>
          </select>
          <span class="caption">A small label after an epoch (its local time), a duration in ms (“1.84 s”) or a byte count (“1.4 MiB”). Not part of the text: it isn’t copied, searched or saved.</span>
        </div>
      </div>
    </div>
  </section>

  <section>
    <h3 class="section-title">Regex Checker</h3>
    <p class="intro">
      {#if isMac}
        Built in: JavaScript, Python, PCRE2, Rust and Go, PostgreSQL, macOS (ICU and grep) and Linux grep and sed
        (close). Java and .NET come as small programs inside Kairo. Perl is the system’s own.
      {:else}
        Built in: JavaScript, Python, PCRE2, Rust and Go, PostgreSQL, Linux grep and sed, and macOS grep (close).
        Java (20 or later), .NET (10 or later) and Perl are the system’s own, where installed.
      {/if}
    </p>
    <div class="langs">
      {#if scanError}
        <span class="caption err">Couldn’t look for them: {scanError}</span>
      {:else if detected === null}
        <span class="caption">Looking…</span>
      {:else}
        {#each detected as d (d.engine)}
          <div class="lang">
            <span class="dot" class:ok={d.found}></span>
            <b>{LANG_NAMES[d.engine] ?? d.engine}</b>
            <span class="caption">{d.found ? `${d.version ?? ''} · ${d.path}` : d.note}</span>
            {#if d.note !== 'built in'}
              <input
                class="path"
                placeholder="Path (optional)"
                value={draft.regexPaths?.[d.engine] ?? ''}
                onchange={(e) => { setPath(d.engine, (e.currentTarget as HTMLInputElement).value); void rescan(); }}
              />
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </section>

  <section>
    <h3 class="section-title">Invisible characters</h3>
    <div class="section-body">
      <label class="tool">
        <input type="checkbox" bind:checked={draft.showInvisibles} />
        <span>Show spaces, tabs, line endings (↵ LF, ␍␊ CRLF, ␍ CR) and hidden characters (zero-width spaces, BOM, no-break spaces, control characters)</span>
      </label>
    </div>
  </section>

  <section>
    <h3 class="section-title">Run Selection in Terminal</h3>
    <p class="intro">
      Tools › Run Selection in Terminal ({keyLabel('runInTerminal')}, also in the editor’s right-click menu and after “&gt;”) runs the selected
      text, or the line at the cursor, in a new shell. Nothing runs until you ask.
    </p>
    <div class="section-body">
      <div class="setting-row span-full">
        <span class="setting-label">Run in</span>
        <div class="input-row left">
          <select class="select-input" bind:value={draft.runIn}>
            {#each shownTerminals as t (t.id)}
              <option value={t.id}>{t.name}{t.installed ? '' : ' (not installed)'}</option>
            {:else}
              <option value={draft.runIn}>This app</option>
            {/each}
          </select>
          <span class="caption">
            This app: in a new terminal tab beside the document. Tools › Run In… and the right-click menu can also
            send it to a host or an open terminal, which Kairo asks you about first.{#if isMac}{' '}Terminal and iTerm2 type
            the text into the new shell, so it lands in your history; the first run asks to let Kairo control them.
            Ghostty, WezTerm and kitty show the text, run it, then leave the shell open.{/if}
          </span>
        </div>
      </div>
      <div class="setting-row span-full">
        <span class="setting-label">Start in</span>
        <div class="input-row left">
          <select class="select-input" bind:value={draft.runStartIn}>
            <option value="workspace">The file’s indexed folder</option>
            <option value="file">The file’s own folder</option>
          </select>
          <span class="caption">A file outside your folders starts in its own folder; an unsaved document in your home folder.</span>
        </div>
      </div>
      <label class="tool">
        <input type="checkbox" bind:checked={draft.runInTab} disabled={!!chosenTerminal && !chosenTerminal.tabs} />
        <span>Open a new tab when a window is open (iTerm2, WezTerm; the others open a window)</span>
      </label>
      <label class="tool">
        <input type="checkbox" bind:checked={draft.runConfirmMultiline} />
        <span>Ask before running more than one line, showing what will run</span>
      </label>
    </div>
  </section>

  <section>
    <h3 class="section-title">Toolbar buttons</h3>
    <p class="intro">
      Tools chosen here get a button in the document toolbar. Every tool is also in the editor’s right-click menu
      and in the Tools palette ({keyLabel('tools')}); {keyLabel('inspect')}{isMac ? ' or ⌥⌘-click' : ' or Ctrl+Alt-click'} inspects the value at the cursor.
      {draft.pinnedTools.length}/{MAX_PINNED} chosen.
    </p>
    <div class="groups">
      {#each groups as g (g)}
        <div class="group">
          <div class="group-title">{g}</div>
          {#each TOOLS.filter((t) => t.group === g) as t (t.id)}
            <label class="tool">
              <input
                type="checkbox"
                checked={draft.pinnedTools.includes(t.id)}
                disabled={!draft.pinnedTools.includes(t.id) && draft.pinnedTools.length >= MAX_PINNED}
                onchange={(e) => setPinned(t.id, (e.currentTarget as HTMLInputElement).checked)}
              />
              <span>{t.title}</span>
            </label>
          {/each}
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .tab-content { padding: 14px 20px; display: flex; flex-direction: column; gap: 16px; overflow-y: auto; flex: 1; }
  section { display: flex; flex-direction: column; }
  .section-title {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
    margin: 0 0 6px 0;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--border-divider);
  }
  .section-body { display: flex; flex-direction: column; gap: 10px; }
  .setting-row { display: flex; gap: 16px; align-items: flex-start; }
  .setting-label { font-size: var(--font-size-sm); min-width: 120px; line-height: 22px; }
  .input-row.left { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .select-input {
    height: 22px;
    padding: 0 6px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
  }
  .caption, .intro { font-size: var(--font-size-xs); color: var(--text-secondary); line-height: 1.4; max-width: 60ch; margin: 0 0 8px; }
  .groups { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 12px 24px; }
  .group { display: flex; flex-direction: column; gap: 3px; }
  .group-title { font-size: var(--font-size-xs); font-weight: 600; color: var(--text-secondary); margin-bottom: 2px; }
  .err { color: var(--red); }
  .langs { display: flex; flex-direction: column; gap: 6px; }
  .lang { display: grid; grid-template-columns: 10px 110px 1fr 180px; gap: 8px; align-items: center; font-size: var(--font-size-sm); }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--text-secondary); opacity: 0.5; }
  .dot.ok { background: var(--green); opacity: 1; }
  .path { height: 22px; padding: 0 6px; font: var(--font-size-xs) var(--font-mono); background: var(--bg-sidebar); border: 1px solid var(--border-subtle); border-radius: var(--radius-sm); color: var(--text-primary); }
  .tool { display: flex; align-items: center; gap: 6px; font-size: var(--font-size-sm); cursor: pointer; }
  .tool input { width: 14px; height: 14px; margin: 0; cursor: pointer; }
  .tool input:disabled { cursor: default; }
  .tool input:disabled + span { opacity: 0.5; }
</style>
