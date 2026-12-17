<script lang="ts">
  /**
   * Shared settings checkbox. The box is drawn by the global rule in
   * app.css; its size and layout live here, as Svelte's scoped styles can't
   * reach into a child.
   */
  interface Props {
    checked: boolean;
    title?: string;
    label?: string;
    /** Box size in px — 15 for standalone toggles, 14 in dense rule rows. */
    size?: number;
  }
  let { checked = $bindable(), title, label, size = 15 }: Props = $props();
</script>

<input
  type="checkbox"
  class="checkbox"
  style="width:{size}px; height:{size}px"
  bind:checked
  {title}
  aria-label={label}
/>

<style>
  .checkbox {
    cursor: pointer;
    flex-shrink: 0;
    margin: 0;
  }
</style>
