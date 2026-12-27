<script lang="ts">
  import { onMount } from 'svelte';
  import { OS, keyCaps, keysOf } from '$lib/shortcuts';
  import { wordsOf } from '$lib/shortcutWords';
  import { errorMessage, showGuide } from '$lib/tauri';

  let failed = $state('');
  async function guide(topic: string) {
    failed = '';
    try { await showGuide(topic); } catch (e) { failed = `The guide did not open: ${errorMessage(e)}`; }
  }

  let version = $state('…');
  let build   = $state('…');

  onMount(async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    const info = await invoke<{ version: string; build: string }>('get_app_version').catch(() => null);
    if (info) { version = info.version; build = info.build; }
  });

  // The keys, from the app's one list ($lib/shortcuts); each part renders as a <kbd>. `caps`: what
  // that list does not hold, such as a key held while clicking.
  type Item = { id?: string; caps?: string[]; desc: string };
  const mac = OS === 'mac';
  const mouse = (onMac: string[], elsewhere: string[], desc: string): Item => ({ caps: mac ? onMac : elsewhere, desc });
  const item = (id: string): Item => ({ id, desc: wordsOf(id) });
  const capsOf = (it: Item) => it.caps ?? (keysOf(it.id!) ? keyCaps(keysOf(it.id!)!, OS) : []);
  /** tab1 to tab9 on one line; nothing when they were given keys that do not go together. */
  function run(id: string, n: number, desc: string): Item {
    const all = Array.from({ length: n }, (_, i) => keyCaps(keysOf(`${id}${i + 1}`) ?? '', OS));
    const held = all[0].slice(0, -1);
    const together = all.every((c, i) => c.at(-1) === String(i + 1) && c.slice(0, -1).join() === held.join());
    return { caps: together ? [...held, `1–${n}`] : [], desc };
  }
  const GROUPS: { title: string; items: Item[] }[] = $derived([
    {
      title: 'General',
      items: [
        item('find'),
        item('findInFiles'),
        item('searchField'),
        item('toggleSidebar'),
        item('newDocument'),
        item('newWindow'),
        item('helpHere'),
      ],
    },
    {
      title: 'Tabs & panes',
      items: [
        item('closeTab'),
        item('reopenClosed'),
        item('split'),
        item('splitDown'),
        item('nextTab'),
        run('tab', 9, 'Go to tab'),
        run('pane', 4, 'Go to pane'),
      ],
    },
    {
      title: 'Editing',
      items: [
        item('save'),
        item('saveAs'),
        item('pinHighlight'),
        mouse(['⌥', 'click'], ['Alt', 'click'], 'Add a cursor'),
        mouse(['⇧', '⌥', 'drag'], ['Shift', 'Alt', 'drag'], 'Select a block'),
      ],
    },
    {
      title: 'Tools',
      items: [
        item('inspect'),
        mouse(['⌥', '⌘', 'click'], ['Ctrl', 'Alt', 'click'], 'Inspect the value clicked'),
        item('tools'),
        item('runInTerminal'),
      ],
    },
    {
      title: 'Code',
      items: [
        mouse(['⌘', 'click'], ['Ctrl', 'click'], 'Go to definition / open a path in a trace'),
        item('definition'),
        item('references'),
        item('back'),
        item('forward'),
        item('symbolsInFile'),
        item('symbolsInWorkspace'),
        item('goToLine'),
        item('bracket'),
      ],
    },
    {
      title: 'Folding',
      items: [
        item('fold'),
        item('unfold'),
        item('foldAll'),
        item('unfoldAll'),
        mouse(['⌥', '⌘', '1–5'], ['Ctrl', 'Alt', '1–5'], 'Fold to level'),
      ],
    },
    {
      title: 'Search',
      items: [
        { caps: ['⏎'], desc: 'Next match' },
        { caps: ['⇧', '⏎'], desc: 'Previous match' },
        { caps: ['esc'], desc: 'Close find' },
      ],
    },
    {
      title: 'Zoom',
      items: [
        item('zoomIn'),
        item('zoomOut'),
        item('zoomReset'),
        mouse(['⌘', 'scroll'], ['Ctrl', 'scroll'], 'Zoom in / out'),
      ],
    },
  ]);
  // Without the ones that have no key on this system.
  const SHORTCUT_GROUPS = $derived(GROUPS.map((g) => ({ title: g.title, items: g.items.map((it) => ({ keys: capsOf(it), desc: it.desc })).filter((it) => it.keys.length) }))
    .filter((g) => g.items.length));
</script>

<div class="about-wrap">
  <div class="logo-row">
    <span class="app-name">Kairo</span>
  </div>

  <dl class="info-list">
    <div class="info-row">
      <dt>Version</dt>
      <dd>{version}</dd>
    </div>
    <div class="info-row">
      <dt>Build</dt>
      <dd>{build}</dd>
    </div>
  </dl>

  <!-- In the document window: this one has no tabs. -->
  <p class="links">
    <button type="button" class="link" onclick={() => void guide('guide.index')}>Kairo Guide</button>
    <button type="button" class="link" onclick={() => void guide('whats-new.latest')}>What’s New</button>
    {#if failed}<span class="credits" role="alert">{failed}</span>{/if}
  </p>

  <section class="shortcuts">
    <h3 class="section-title">Keyboard shortcuts</h3>
    <div class="shortcut-grid">
      {#each SHORTCUT_GROUPS as group}
        <div class="group">
          <h4 class="group-title">{group.title}</h4>
          {#each group.items as sc}
            <div class="shortcut-row">
              <span class="keys">
                {#each sc.keys as k}
                  <kbd>{k}</kbd>
                {/each}
              </span>
              <span class="desc">{sc.desc}</span>
            </div>
          {/each}
        </div>
      {/each}
    </div>
    <p class="credits">Change them in Settings › Shortcuts.</p>
  </section>

  <p class="credits">
    Passphrases use the EFF Long Wordlist by the Electronic Frontier Foundation (CC BY 3.0 US).
  </p>
</div>

<style>
  .credits {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
  .links { display: flex; align-items: baseline; gap: 18px; margin: 0; }
  .link { padding: 0; background: none; border: 0; color: var(--accent-line, var(--accent)); font: inherit; font-size: var(--font-size-sm); cursor: pointer; }
  .link:hover { text-decoration: underline; }
  .about-wrap {
    padding: 32px 28px 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    overflow-y: auto;
  }

  .logo-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .app-name {
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--text-primary);
  }

  .info-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
  }

  .info-row {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }

  dt {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    width: 72px;
    flex-shrink: 0;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    font-weight: 500;
  }

  dd {
    font-size: var(--font-size-sm);
    color: var(--text-primary);
    font-family: var(--font-mono);
    margin: 0;
  }

  /* ── Shortcuts ─────────────────────────────────────────── */
  .shortcuts { display: flex; flex-direction: column; gap: 12px; }

  .section-title {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
    margin: 0;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border-divider);
  }

  .shortcut-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 18px 28px;
  }

  .group { display: flex; flex-direction: column; gap: 6px; }

  .group-title {
    font-size: var(--font-size-xs);
    font-weight: 600;
    color: var(--text-primary);
    margin: 0 0 2px 0;
  }

  .shortcut-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .keys {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 18px;
    height: 20px;
    padding: 0 5px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-bottom-width: 2px;
    border-radius: 4px;
    color: var(--text-primary);
    font-family: var(--font-system);
    font-size: 11px;
    line-height: 1;
  }

  .desc {
    font-size: var(--font-size-sm);
    color: var(--text-secondary);
    text-align: right;
  }
</style>
