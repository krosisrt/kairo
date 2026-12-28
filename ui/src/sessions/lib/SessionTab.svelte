<script lang="ts">
  /** The inside of a session's tab: its kind (in the host's colour, or the kind's own), its name, and what needs a look
   *  (SKEIN-27: a command that ended in the background; a session that is not logged; broadcast). */
  import Icon from './Icon.svelte';
  import { noticeText } from './notices';
  import { filesVia } from './hosts.svelte';
  import { sessionIcon } from './sessionIcon';
  import { tabs } from './tabs.svelte';
  import { sessions } from './bridge.svelte';
  import type { TabSession } from './tabInfo';

  let { id, session, pinned = false }: { id: string; session: TabSession; pinned?: boolean } = $props();

  /** Until the sessions are loaded there is none: the name alone. */
  const t = $derived(tabs.byId(id));
  const Kind = $derived(sessionIcon(session.kind));
</script>

<span class="kind" class:database={session.kind === 'database'} style:color={t?.color ?? null}><Kind size={13} /></span>
{#if !pinned}
  <span
    class="name"
    class:ended={t && ((t.state !== 'running' && t.state !== 'starting' && t.state !== 'idle') || t.db?.state === 'lost')}
    class:idle={!t || (t.state === 'idle' && (t.kind === 'local' || t.kind === 'ssh' || t.db?.state === 'closed'))}>{session.title}</span
  >
{/if}
{#if t}
  {#if t.notice}
    {@const n = t.notice}
    {#if n.kind === 'trigger'}
      <span class="notice trigger" title="Trigger “{n.command}” acted" aria-label="Trigger {n.command} acted"><Icon name="bell" size={10} strokeWidth={2.5} /></span>
    {:else}
      <span
        class="notice {n.kind}"
        title="{noticeText({ ...n, kind: n.kind })}{n.command ? `: ${n.command}` : ''}"
        aria-label={noticeText({ ...n, kind: n.kind })}>{n.kind === 'failed' ? (n.exit ?? '!') : n.kind === 'quiet' ? '' : '✓'}</span
      >
    {/if}
  {/if}
  <!-- Every session is logged (D7): only a tab that is NOT logged is marked. -->
  {#if t.state === 'running' && (t.logFailed || !t.logPath)}
    <span class="unlogged" class:failed={t.logFailed} title={t.logFailed ? `Log stopped: ${t.logError}` : `Not logged: ${t.logError ?? ''}`} aria-label="Not logged">○</span>
  {/if}
  {#if t.kind === 'files' && filesVia(t.target) === 'ftp'}
    <!-- Plain FTP (SKEIN-41): the password and the files travel unencrypted. -->
    <span class="unencrypted" title="Unencrypted: plain FTP sends the password and the files in clear" aria-label="Unencrypted">⚠︎</span>
  {/if}
  {#if t.db?.about?.protection.warn}
    <!-- A query tab (SKEIN-68): someone on the way could read it, or pose as the server. -->
    <span class="unencrypted" title={t.db.about.protection.detail} aria-label={t.db.about.protection.text}>⚠︎</span>
  {/if}
  {#if tabs.broadcast && (t.kind === 'ssh' || t.kind === 'local')}
    <button
      class="broadcast"
      class:in={t.inBroadcast}
      aria-label={t.inBroadcast ? `Leave ${t.title} out of broadcast` : `Include ${t.title} in broadcast`}
      title={t.inBroadcast ? 'Receives broadcast input: click to leave it out' : 'Left out of broadcast: click to include'}
      onpointerdown={(e) => e.stopPropagation()}
      onclick={(e) => {
        e.stopPropagation();
        t.inBroadcast = !t.inBroadcast;
        sessions.focus();
      }}><Icon name={t.inBroadcast ? 'on' : 'off'} size={11} /></button
    >
  {/if}
{/if}

<style>
  .kind {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    color: var(--tab-terminal);
  }
  .kind.database {
    color: var(--tab-database);
  }
  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name.ended {
    color: var(--text-tertiary);
    font-style: italic;
  }
  .name.idle {
    opacity: 0.55;
    font-style: italic;
  }
  /* A notice (SKEIN-27): green check done, the exit code in red, an amber dot quiet (macOS's
     system colours, as the tunnels' dots: theme-kit has no status tokens). */
  .notice {
    flex: none;
    margin-left: 4px;
    font-size: 10px;
    font-weight: 600;
    line-height: 1;
  }
  .notice.done {
    color: #34c759;
  }
  .notice.failed {
    color: var(--danger);
  }
  /* A trigger acted: macOS's system blue (the accent is grey in some themes, Slate's). */
  .notice.trigger {
    display: inline-flex;
    color: #0a84ff;
  }
  .notice.quiet {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ff9500;
  }
  .unlogged,
  .unencrypted {
    flex-shrink: 0;
    font-size: 11px;
    line-height: 1;
    color: var(--text-tertiary);
  }
  .unlogged.failed {
    color: var(--group-staging);
  }
  .unencrypted {
    color: var(--danger);
  }
  .broadcast {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    /* Beside ×, away from where a click selects the tab. */
    margin-left: 2px;
    padding: 0 2px;
    background: transparent;
    border: none;
    color: var(--text-tertiary);
    font-size: 11px;
    line-height: 1;
  }
  .broadcast.in {
    color: var(--danger);
  }
</style>
