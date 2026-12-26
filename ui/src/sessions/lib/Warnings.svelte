<script lang="ts">
  /** What Skein could not read (the ssh config, macros, highlight rules, saved queries), in a popover
   *  over the sidebar footer's warning icon (owner, 2026-12-25). The text can be selected. */
  import { onMount } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { placeMenu } from './paneMenu';

  let { x, y, warnings, onclose }: {
    /** The popover's lower left corner. */
    x: number;
    y: number;
    warnings: string[];
    /** `refocus`: closed with Esc, so the keys go back to the terminal. */
    onclose: (refocus: boolean) => void;
  } = $props();

  let box: HTMLDivElement;
  let height = $state(0);
  let win = $state({ w: innerWidth, h: innerHeight });
  // Again when the list changes while it is open: its lower edge stays over the footer.
  const pos = $derived(placeMenu({ x, y, up: true }, { w: 340, h: height }, win));

  onMount(() => box.focus());
</script>

<svelte:window
  onpointerdowncapture={(e) => {
    // The footer's icon closes it itself.
    if (!box.contains(e.target as Node) && !(e.target as Element).closest?.('.warnings-btn')) onclose(false);
  }}
  onresize={() => onclose(false)}
/>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="warnings tk-popover"
  role="dialog"
  aria-label="Warnings"
  tabindex="-1"
  bind:this={box}
  bind:offsetHeight={height}
  style:left="{pos.x}px"
  style:top="{pos.y}px"
  onkeydown={(e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    onclose(true);
  }}
  transition:fadeMotion
>
  <h3>{warnings.length === 1 ? '1 warning' : `${warnings.length} warnings`}</h3>
  <ul>
    {#each warnings as w, i (i)}<li>{w}</li>{/each}
  </ul>
</div>

<style>
  /* theme-kit's .tk-popover draws it (STYLE.md, Dialogs and popovers). */
  .warnings {
    position: fixed;
    z-index: 25;
    width: 340px;
    max-width: calc(100vw - 8px);
    max-height: min(360px, calc(100vh - 40px));
    overflow-y: auto;
    outline: none;
  }
  h3 {
    margin: 0;
    padding: 4px 8px;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: 6px 8px;
    line-height: 1.5;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  li + li {
    border-top: 1px solid var(--border-divider);
  }
</style>
