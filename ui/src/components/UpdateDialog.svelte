<script lang="ts">
  /**
   * The update dialog (OCU-56): draws `updates.step` (lib/updates.svelte.ts). Mounted once by
   * App, in each document window; Kairo › Check for Updates… and the title bar's chip open it.
   */
  import { tick } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { dialog } from '$lib/dialog.svelte';
  import { quitApp } from '$lib/tauri';
  import { downloadFraction, downloadText, updates } from '$lib/updates.svelte';

  let { onclosed }: {
    /** The dialog went away. Given where a terminal may be under it: the dialog then takes the focus,
     *  or the session would get the keys, and here the terminal has them back. */
    onclosed?: () => void;
  } = $props();

  const step = $derived(updates.step);
  // Out of the way while restarting: the windows then ask about unsaved changes, in the app's
  // own dialog, and this one comes back only if a window keeps them.
  const shown = $derived(step.kind !== 'closed' && step.kind !== 'restarting');

  let box: HTMLElement | undefined = $state();
  let wasShown = false;
  // At each step on its default button, when it has one.
  $effect(() => {
    void step.kind;
    if (!onclosed) return;
    if (shown) {
      wasShown = true;
      void tick().then(() => (box?.querySelector<HTMLElement>('.tk-primary') ?? box)?.focus());
    } else if (wasShown) {
      wasShown = false;
      onclosed();
    }
  });

  /** Quit, so that the waiting version installs; unsaved edits are asked about first. */
  function quit() {
    updates.close();
    void quitApp();
  }

  /** Enter: the default button of the step, if it has one. */
  function primary() {
    if (step.kind === 'available' && !step.info.waits) void updates.install();
    else if (step.kind === 'available') updates.close();
    else if (step.kind === 'latest' || step.kind === 'installed' || step.kind === 'error') updates.close();
  }

  // While it is up it owns the keyboard, as the app's dialog does; that one, when it asks
  // something meanwhile, comes first.
  function onKeydown(e: KeyboardEvent) {
    if (!shown || dialog.current) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      updates.close();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      primary();
    } else if ((e.metaKey || e.ctrlKey) && !['c', 'a'].includes(e.key.toLowerCase())) {
      // ⌘C and ⌘A for the notes; nothing else reaches the app underneath.
      e.preventDefault();
      e.stopPropagation();
    }
  }
</script>

<svelte:window onkeydowncapture={onKeydown} />

{#if shown}
  <!-- The family's dialog (theme-kit .tk-backdrop, .tk-dialog-box, .tk-dialog-actions; STYLE
       "Dialogs and popovers"); only a click on the backdrop itself closes it. -->
  <div class="tk-backdrop update-backdrop" role="presentation"
       onclick={(e) => { if (e.target === e.currentTarget) updates.close(); }}
       in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-labelledby="update-title" tabindex="-1" bind:this={box}>
      {#if step.kind === 'checking'}
        <h2 id="update-title">Checking for updates…</h2>
        <div class="update-progress tk-progress tk-waiting" aria-hidden="true"><div class="tk-progress-fill" style="width: 0%"></div></div>
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog" onclick={() => updates.close()}>Cancel</button>
        </div>
      {:else if step.kind === 'latest'}
        <h2 id="update-title">Kairo {step.version} is the latest version.</h2>
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog tk-primary" onclick={() => updates.close()}>OK</button>
        </div>
      {:else if step.kind === 'available' && step.info.waits}
        <!-- Linux: the system installs it, and only while Kairo is closed. -->
        <h2 id="update-title">Kairo {step.info.version} is ready</h2>
        <p class="update-line">You have {step.info.current}. The new version installs by itself within a few minutes of closing every Kairo window.</p>
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog" onclick={quit}>Quit Kairo</button>
          <button class="tk-btn tk-dialog tk-primary" onclick={() => updates.close()}>OK</button>
        </div>
      {:else if step.kind === 'available'}
        <h2 id="update-title">Kairo {step.info.version} is available</h2>
        <p class="update-line">
          You have {step.info.current}.{#if step.info.date}{' '}Released {step.info.date}.{/if}
        </p>
        {#if step.info.notes.trim()}
          <div class="update-notes">{step.info.notes.trim()}</div>
        {/if}
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog" onclick={() => updates.close()}>Later</button>
          <button class="tk-btn tk-dialog tk-primary" onclick={() => void updates.install()}>Install and Restart</button>
        </div>
      {:else if step.kind === 'downloading'}
        <h2 id="update-title">Updating to Kairo {step.info.version}</h2>
        <div class="update-progress tk-progress" class:tk-waiting={step.total !== null && !step.downloaded}
             class:tk-indeterminate={step.total === null} aria-hidden="true">
          <!-- With no size known, the indeterminate bar sizes its own fill. -->
          <div class="tk-progress-fill"
               style:width={step.total === null ? null : `${downloadFraction(step.downloaded, step.total) * 100}%`}></div>
        </div>
        <p class="update-line">{downloadText(step.downloaded, step.total)}</p>
      {:else if step.kind === 'installing'}
        <h2 id="update-title">Updating to Kairo {step.info.version}</h2>
        <div class="update-progress tk-progress tk-waiting" aria-hidden="true"><div class="tk-progress-fill" style="width: 0%"></div></div>
        <p class="update-line">Installing…</p>
      {:else if step.kind === 'installed'}
        <h2 id="update-title">Kairo {step.info.version} is installed and starts the next time you open Kairo.</h2>
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog tk-primary" onclick={() => updates.close()}>OK</button>
        </div>
      {:else if step.kind === 'error'}
        <h2 id="update-title">{step.title}</h2>
        <p class="update-line update-error">{step.message}</p>
        <div class="tk-dialog-actions">
          <button class="tk-btn tk-dialog tk-primary" onclick={() => updates.close()}>OK</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Above every popover and the omnibox, below the app's own dialog (2000): a question it asks
     meanwhile comes first. */
  .update-backdrop { z-index: 1990; }

  .tk-dialog-box:focus { outline: none; }

  h2 { word-break: break-word; }

  .update-line {
    margin: 0;
    color: var(--text-secondary);
  }
  .update-error {
    white-space: pre-line;
    word-break: break-word;
  }

  .update-progress { margin: 10px 0 8px; }

  /* The release notes as written: plain text, its line breaks kept. */
  .update-notes {
    margin-top: 10px;
    max-height: 240px;
    overflow-y: auto;
    padding: 8px 10px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
