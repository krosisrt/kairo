<script lang="ts">
  import { onMount } from 'svelte';

  let version = $state('…');
  let build   = $state('…');

  onMount(async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    const info = await invoke<{ version: string; build: string }>('get_app_version').catch(() => null);
    if (info) { version = info.version; build = info.build; }
  });

  // Keyboard shortcuts, grouped. Each `keys` entry renders as a sequence of <kbd>.
  const SHORTCUT_GROUPS: { title: string; items: { keys: string[]; desc: string }[] }[] = [
    {
      title: 'General',
      items: [
        { keys: ['⌘', 'F'],  desc: 'Find in file' },
        { keys: ['⌘', '/'],  desc: 'Search files' },
        { keys: ['⌘', 'B'],  desc: 'Toggle sidebar' },
        { keys: ['⌘', 'N'],       desc: 'New document' },
        { keys: ['⌘', '⇧', 'N'],  desc: 'New window' },
      ],
    },
    {
      title: 'Tabs & columns',
      items: [
        { keys: ['⌘', 'W'],       desc: 'Close tab' },
        { keys: ['⌘', '⇧', 'T'],  desc: 'Reopen closed tab' },
        { keys: ['⌘', '\\'],      desc: 'Split into a new column' },
        { keys: ['⌘', '1–3'],     desc: 'Go to column' },
      ],
    },
    {
      title: 'Editing',
      items: [
        { keys: ['⌘', 'S'],       desc: 'Save' },
        { keys: ['⌘', '⇧', 'S'],  desc: 'Save As…' },
        { keys: ['⌥', 'Space'],   desc: 'Pin highlight' },
        { keys: ['⌥', 'click'],   desc: 'Add a cursor' },
        { keys: ['⇧', '⌥', 'drag'], desc: 'Select a block' },
      ],
    },
    {
      title: 'Tools',
      items: [
        { keys: ['⌘', 'I'],             desc: 'Inspect the value at the cursor' },
        { keys: ['⌥', '⌘', 'click'],    desc: 'Inspect the value clicked' },
        { keys: ['⌘', '⇧', 'P'],        desc: 'All tools' },
      ],
    },
    {
      title: 'Code',
      items: [
        { keys: ['⌘', 'click'],     desc: 'Go to definition / open a path in a trace' },
        { keys: ['F12'],            desc: 'Go to definition' },
        { keys: ['⇧', 'F12'],       desc: 'Find all references' },
        { keys: ['⌃', '−'],         desc: 'Back' },
        { keys: ['⌃', '⇧', '−'],    desc: 'Forward' },
        { keys: ['⌘', '⇧', 'O'],    desc: 'Go to symbol in file' },
        { keys: ['⌘', 'T'],         desc: 'Go to symbol in workspace' },
        { keys: ['⌃', 'G'],         desc: 'Go to line' },
        { keys: ['⌘', '⇧', '\\'],   desc: 'Go to matching bracket' },
      ],
    },
    {
      title: 'Folding',
      items: [
        { keys: ['⌥', '⌘', '['],          desc: 'Fold' },
        { keys: ['⌥', '⌘', ']'],          desc: 'Unfold' },
        { keys: ['⌘', 'K', '⌘', '0'],     desc: 'Fold all' },
        { keys: ['⌘', 'K', '⌘', 'J'],     desc: 'Unfold all' },
        { keys: ['⌘', 'K', '⌘', '1–5'],   desc: 'Fold to level' },
      ],
    },
    {
      title: 'Search',
      items: [
        { keys: ['⏎'],       desc: 'Next match' },
        { keys: ['⇧', '⏎'],  desc: 'Previous match' },
        { keys: ['esc'],     desc: 'Close find' },
      ],
    },
    {
      title: 'Zoom',
      items: [
        { keys: ['⌘', '+'],       desc: 'Zoom in' },
        { keys: ['⌘', '−'],       desc: 'Zoom out' },
        { keys: ['⌘', '0'],       desc: 'Reset zoom' },
        { keys: ['⌘', 'scroll'],  desc: 'Zoom in / out' },
      ],
    },
  ];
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
