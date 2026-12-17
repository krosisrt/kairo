<script lang="ts">
  interface Props {
    isIndexing: boolean;
    statusText: string;
  }

  let { isIndexing, statusText }: Props = $props();
</script>

<header class="toolbar">
  <div class="toolbar-left">
    <span class="app-name">Kairo</span>
  </div>

  <div class="toolbar-right">
    <div class="status-dot" class:spinning={isIndexing} title={isIndexing ? 'Indexing…' : 'Idle'}></div>
    {#if statusText}
      <span class="status-text">{statusText}</span>
    {/if}
  </div>
</header>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    height: var(--toolbar-height);
    padding: 0 12px;
    background: var(--bg-toolbar);
    box-shadow: var(--shadow-toolbar);
    flex-shrink: 0;
    gap: 8px;
    z-index: 10;
  }

  .toolbar-left  { display: flex; align-items: center; flex: 1; min-width: 0; }
  .toolbar-right { display: flex; align-items: center; gap: 6px; flex-shrink: 0; }

  .app-name {
    font-size: var(--font-size-md);
    font-weight: 600;
    letter-spacing: -0.3px;
    color: var(--text-primary);
  }

  .status-text {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--green);
    flex-shrink: 0;
    transition: background var(--motion-fast) var(--ease-standard);
  }
  .status-dot.spinning {
    background: var(--orange);
    animation: pulse 1s ease-in-out infinite;
  }
  /* The pulse says work is going on; under "Reduce motion" the orange says it alone. */
  @media (prefers-reduced-motion: reduce) {
    .status-dot.spinning { animation: none; }
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50%       { opacity: 0.3; }
  }
</style>
