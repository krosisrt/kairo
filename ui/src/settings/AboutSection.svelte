<script lang="ts">
  import { onMount } from 'svelte';
  import { errorMessage, showGuide } from '$lib/tauri';

  let { onshortcuts }: { onshortcuts: () => void } = $props();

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
    <button type="button" class="link" onclick={onshortcuts}>Keyboard shortcuts</button>
    {#if failed}<span class="credits" role="alert">{failed}</span>{/if}
  </p>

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
    padding: 14px 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 20px;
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
</style>
