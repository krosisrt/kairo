<script lang="ts">
  /** How a macro or a saved query looks in the Library and on its bar: an icon and a colour (SKEIN-39). */
  import { MORE_COLOURS } from '@krosis/theme-kit';
  import { ColourSwatch } from '@krosis/theme-kit/svelte';
  import IconPicker from './IconPicker.svelte';
  import { ICONS } from './library';
  import { ui } from './interface.svelte';
  import LucideIcon from './LucideIcon.svelte';
  import { iconNode } from './lucide.svelte';

  let {
    icon = $bindable(),
    color = $bindable(),
    name,
    kind,
  }: {
    /** '': none. */
    icon: string;
    color: string;
    /** What the bar shows without an icon. */
    name: string;
    kind: 'macro' | 'query';
  } = $props();

  const drawn = $derived(icon !== '' && !!iconNode(icon));
</script>

<div class="look">
  <div class="line">
    <span class="preview" title="How the bar shows it">
      {#if drawn && ui.macroBar !== 'label'}<LucideIcon name={icon} size={14} color={color || 'currentColor'} />{/if}
      {#if !drawn || ui.macroBar !== 'icon'}<span style:color={icon ? null : color || null}>{name}</span>{/if}
    </span>
    <span class="mini">Colour
      <ColourSwatch label="{kind === 'macro' ? 'Macro' : 'Query'} colour" value={color || null} more={MORE_COLOURS} defaultLabel="Default" defaultNote="the normal text colour" onchange={(v) => (color = v ?? '')} />
    </span>
    {#if icon}<button type="button" class="tk-btn" onclick={() => (icon = '')}>No icon</button>{/if}
  </div>
  <IconPicker value={icon} suggested={ICONS[kind]} onpick={(n) => (icon = n)} />
</div>

<style>
  .look {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .preview {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    padding: 2px 8px;
    overflow: hidden;
    border-radius: 5px;
    background: var(--bg-sidebar);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mini {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    color: var(--text-tertiary);
  }
</style>
