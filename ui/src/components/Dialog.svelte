<script lang="ts">
  /** Renders the current request of the `dialog` store. Mounted once, by App. */
  import { tick } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { dialog, type DialogButton } from '$lib/dialog.svelte';

  const req = $derived(dialog.current);
  let input = $state('');
  let inputEl = $state<HTMLInputElement | undefined>();

  const primary = $derived<DialogButton | undefined>(
    req ? (req.buttons.find((b) => b.primary) ?? req.buttons.find((b) => !b.cancel)) : undefined,
  );

  // Seed the text field for each new prompt and put the cursor in it.
  $effect(() => {
    if (req?.input === undefined) return;
    input = req.input;
    tick().then(() => { inputEl?.focus(); inputEl?.select(); });
  });

  function choose(b: DialogButton) {
    dialog.answer(b.value, req?.input !== undefined ? input : undefined);
  }

  // While a dialog is up it owns the keyboard: Enter / Escape answer it, and
  // nothing reaches the app's own shortcuts underneath.
  function onKeydown(e: KeyboardEvent) {
    if (!req) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dialog.dismiss();
    } else if (e.key === 'Enter' && primary) {
      e.preventDefault();
      e.stopPropagation();
      choose(primary);
    } else if (e.metaKey || e.ctrlKey) {
      // Let ⌘C / ⌘V / ⌘A work in the text field; block everything else.
      if (!(req.input !== undefined && ['c', 'v', 'x', 'a', 'z'].includes(e.key.toLowerCase()))) {
        e.preventDefault();
        e.stopPropagation();
      }
    }
  }
</script>

<svelte:window onkeydowncapture={onKeydown} />

{#if req}
  <!-- The family's dialog (theme-kit .tk-backdrop, .tk-dialog-box, .tk-dialog-actions): the box
       sits inside the backdrop, so a click on the box reaches the backdrop too; only a click on
       the backdrop itself dismisses (STYLE "Dialogs and popovers"). -->
  <div class="tk-backdrop modal-backdrop" role="presentation"
       onclick={(e) => { if (e.target === e.currentTarget) dialog.dismiss(); }}
       in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-label={req.message}>
      <h2 class="modal-msg">{req.message}</h2>
      {#if req.detail}
        <p class="modal-detail">{req.detail}</p>
      {/if}
      {#if req.input !== undefined}
        <input class="modal-input" type="text" bind:this={inputEl} bind:value={input} />
      {/if}
      <div class="tk-dialog-actions">
        {#each req.buttons as b (b.value)}
          <button
            class="tk-btn tk-dialog"
            class:tk-primary={b === primary && !b.danger}
            class:tk-danger={b.danger}
            onclick={() => choose(b)}
          >{b.label}</button>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  /* Above every popover and the omnibox. */
  .modal-backdrop { z-index: 2000; }

  .modal-msg { word-break: break-word; }

  .modal-detail {
    color: var(--text-secondary);
    white-space: pre-line;
    word-break: break-word;
    max-height: 40vh;
    overflow-y: auto;
  }

  .modal-input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin-top: 10px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    font-family: var(--font-system);
    padding: 5px 8px;
    outline: none;
  }

  .modal-input:focus {
    border-color: var(--accent, #007aff);
  }
  /* The buttons are the family's (theme-kit controls.css): 28 px in a dialog,
     the primary in the accent, a destructive one in red. */
</style>
