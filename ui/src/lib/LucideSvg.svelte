<script lang="ts" module>
  /** A Lucide drawing: its elements, each a tag and its attributes. */
  export type IconNode = [tag: string, attrs: Record<string, string | number>][];
</script>

<script lang="ts">
  import type { SVGAttributes } from 'svelte/elements';

  let {
    name,
    node,
    size = 24,
    color = 'currentColor',
    strokeWidth = 2,
    class: extra,
    ...rest
  }: { name: string; node: IconNode; size?: number | string; color?: string; strokeWidth?: number | string } & SVGAttributes<SVGSVGElement> = $props();
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  viewBox="0 0 24 24"
  fill="none"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  {...rest}
  width={size}
  height={size}
  stroke={color}
  stroke-width={strokeWidth}
  class={['lucide-icon', 'lucide', `lucide-${name}`, extra]}
>
  {#each node as [tag, attrs], i (i)}
    <svelte:element this={tag} {...attrs} />
  {/each}
</svg>
