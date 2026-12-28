<script lang="ts">
  /**
   * A macro or a saved query on its bar: the icon, the name, or both, as Settings › Library says for both
   * bars (`[app] macro_bar`). One without an icon shows its name. ▶: it runs a query, reading only.
   */
  import Icon from './Icon.svelte';
  import { ui } from './interface.svelte';
  import LucideIcon from './LucideIcon.svelte';
  import { iconNode } from './lucide.svelte';

  let {
    name,
    icon = null,
    color = null,
    play = false,
    title,
    onclick,
  }: { name: string; icon?: string | null; color?: string | null; play?: boolean; title: string; onclick: (e: MouseEvent) => void } = $props();

  const shown = $derived(icon && ui.macroBar !== 'label' && iconNode(icon) ? icon : null);
  const alone = $derived(shown !== null && ui.macroBar === 'icon');
</script>

<button type="button" class="tk-btn" class:icon-only={alone} {title} aria-label={name} {onclick}>
  {#if play}<Icon name="play" size={9} />{/if}
  {#if shown}<LucideIcon name={shown} size={13} color={color ?? 'currentColor'} />{/if}
  {#if !alone}<span style:color={shown ? null : color}>{name}</span>{/if}
</button>

<style>
  button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
  }
  /* SKEIN-39: an icon alone is a square button. */
  .icon-only {
    justify-content: center;
    min-width: 22px;
    padding-inline: 4px;
  }
</style>
