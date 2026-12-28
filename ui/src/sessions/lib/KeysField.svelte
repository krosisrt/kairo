<script lang="ts">
  /** The shortcut of a macro or a saved query: a button that takes the next keys pressed. */
  import { keysFromEvent } from './macroEdit';
  import { showKeys } from './macros';
  import type { Platform } from './platform';

  let {
    value = $bindable(),
    recording = $bindable(false),
    os,
    refuse = () => '',
    onrefused = () => {},
  }: {
    /** '': none. */
    value: string;
    recording?: boolean;
    os: Platform;
    /** Why these keys cannot be taken, or ''. */
    refuse?: (e: KeyboardEvent, keys: string) => string;
    /** What `refuse` said; '' once keys were taken. */
    onrefused?: (why: string) => void;
  } = $props();

  // On the window: WebKit does not focus a button when it is clicked, so the button's own keydown would
  // never come (the Mac look of 0ed1877).
  /** The key-up of a recorded combination would press a focused button again (Space, Enter). */
  let swallowUp = false;
  function onkeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape' && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
      recording = false;
      return;
    }
    const k = keysFromEvent(e);
    if (!k) return;
    const why = refuse(e, k);
    if (!why) value = k;
    onrefused(why && `${showKeys(k, os)}: ${why}`);
    recording = false;
    swallowUp = true;
  }
</script>

<svelte:window
  onkeydowncapture={onkeydown}
  onkeyupcapture={(e) => {
    if (swallowUp) e.preventDefault();
    swallowUp = false;
  }}
/>

<span class="keys">
  <button type="button" class="tk-btn keycap" class:recording aria-label="Shortcut" onclick={() => (recording = !recording)}>{recording ? 'Press the keys…' : value ? showKeys(value, os) : 'None'}</button>
  {#if value && !recording}<button type="button" class="tk-btn" onclick={() => (value = '')}>Clear</button>{/if}
</span>

<style>
  .keys {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .keycap {
    min-width: 120px;
  }
  .keycap.recording {
    border-color: var(--accent-line);
    color: var(--accent-line);
  }
</style>
