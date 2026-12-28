<script lang="ts">
  /**
   * The sessions' pages of Settings (docs/one-app/PLAN.md §6: one window, both stores). They write
   * hosts.toml and its neighbours, each change at once, and ask in this page's own dialog. A chunk
   * of its own, loaded with the first of them.
   */
  import { onMount, tick } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { emit, listen } from '@tauri-apps/api/event';
  import '../sessions/sessions.css';
  import type { AppSettings } from '$lib/settings';
  import { setAsker, type Question } from '$sessions/dialog';
  import { followInterface, watchInterface } from '$sessions/interface.svelte';
  import { plainInputs } from '$sessions/plainInput';
  import { savedNote } from '$sessions/saved.svelte';
  import type { Look } from '$sessions/skeinImport';
  import SecretsPanel from '$sessions/SecretsPanel.svelte';
  import SshConfigPanel from '$sessions/SshConfigPanel.svelte';
  import LibraryPage from '../sessions/settings/LibraryPage.svelte';
  import SessionsPanel from '../sessions/settings/SessionsPanel.svelte';
  import SkeinImport from '../sessions/settings/SkeinImport.svelte';
  import TerminalPanel from '../sessions/settings/TerminalPanel.svelte';

  let { page, settings, onsaved }: { page: string; settings: AppSettings; onsaved: () => void } = $props();

  $effect.pre(() => followInterface(settings));
  $effect(() => {
    if (savedNote.on) onsaved();
  });
  onMount(() => {
    setAsker(ask);
    plainInputs();
    return watchInterface();
  });

  /** The last lines of the terminal used last, for the rule editor's preview: every document window
   *  with a terminal in front answers, with when it was last used. */
  async function recent(): Promise<string[]> {
    const got: { at: number; lines: string[] }[] = [];
    const un = await listen<{ at: number; lines: string[] }>('settings-recent', (e) => got.push(e.payload));
    await emit('settings-recent-request').catch(() => {});
    await new Promise((r) => setTimeout(r, 300));
    un();
    return got.sort((a, b) => b.at - a.at)[0]?.lines ?? [];
  }

  /** What Skein left on this computer; none where it never was. Its import comes first on its page
   *  until something was taken, and last from then on. */
  let look = $state<Look | null>(null);
  let lookError = $state('');
  async function lookForSkein() {
    look = await invoke<Look | null>('skein_look');
    lookError = '';
  }
  let connections = $state<SshConfigPanel>();
  let looked = false;
  $effect(() => {
    if (page !== 'connections' || looked) return;
    looked = true;
    lookForSkein().catch((e) => (lookError = String(e)));
  });

  let question = $state<(Question & { value: string; resolve: (v: string | null) => void }) | null>(null);
  let questionFocus: HTMLElement | undefined = $state();
  function ask(q: Question): Promise<string | null> {
    return new Promise((resolve) => {
      question?.resolve(null);
      question = { ...q, value: q.value ?? '', resolve };
      void tick().then(() => questionFocus?.focus());
    });
  }
  function answer(ok: boolean) {
    question?.resolve(ok ? question.value : null);
    question = null;
  }
  // Esc answers the question; without one it does not close the window here, as it does on the other
  // pages: a macro half written would go with it.
  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (question) {
      e.preventDefault();
      answer(false);
    }
    e.stopPropagation();
  }
</script>

<svelte:body onkeydown={onKey} />

<div class="page">
  {#if page === 'macros'}
    <LibraryPage />
  {:else if page === 'terminal'}
    <TerminalPanel {recent} />
  {:else if page === 'connections'}
    {#if lookError}<p role="alert">What Skein left here could not be read: {lookError}</p>{/if}
    {#if look && !look.taken}<SkeinImport {look} onlook={lookForSkein} ontaken={() => void connections?.load()} />{/if}
    <SshConfigPanel bind:this={connections}><SessionsPanel part="files" /></SshConfigPanel>
    {#if look?.taken}<SkeinImport {look} onlook={lookForSkein} ontaken={() => void connections?.load()} />{/if}
  {:else if page === 'secrets'}
    <SecretsPanel />
  {/if}
</div>

{#if question}
  <div class="modal-back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
    <form
      class="modal tk-dialog-box"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="q-title"
      onsubmit={(e) => {
        e.preventDefault();
        answer(true);
      }}
    >
      <h2 id="q-title">{question.title}</h2>
      <p>{question.text}</p>
      <div class="buttons tk-dialog-actions">
        <button type="button" class="tk-btn tk-dialog" onclick={() => answer(false)}>Cancel</button>
        <button type="submit" class="tk-btn tk-dialog tk-primary" bind:this={questionFocus}>{question.ok ?? 'OK'}</button>
      </div>
    </form>
  </div>
{/if}

<style>
  /* The shell's own padding, which Kairo's pages do without (SettingsApp). */
  .page {
    flex: 1;
    min-height: 0;
    padding: 14px 20px 20px;
    overflow: auto;
    box-sizing: border-box;
  }
  .page :global(*) {
    box-sizing: border-box;
  }
  .modal.tk-dialog-box {
    width: min(420px, calc(100% - 32px));
  }
</style>
