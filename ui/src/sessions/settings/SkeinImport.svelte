<script lang="ts">
  /**
   * The one-off import from the separate Skein app (docs/one-app/PLAN.md §10), in Settings ›
   * Connections when its folder is on this computer: what was found, what to take, what was left out.
   * The passwords are taken one by one, as macOS asks for each.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { emit } from '@tauri-apps/api/event';
  import { SettingRow, SettingsSection } from '@krosis/theme-kit/svelte';
  import { SCHEMES_CHANGED } from '$lib/tauri';
  import { isMac } from '$lib/shortcuts';
  import { type Kind, type Line, type Look, lines, type Report, rows, secretLine, type TakenSecret } from '$sessions/skeinImport';

  let { look, onlook, ontaken }: { look: Look; onlook: () => Promise<void>; ontaken: () => void } = $props();

  let error = $state('');
  /** What is going on, while it is. */
  let busy = $state('');
  let done = $state<Line[] | null>(null);
  let changed = $state<Partial<Record<Kind, boolean>>>({});
  let passwords = $state(false);
  let not = $state<Record<string, boolean>>({});
  /** Why there can be no passwords. */
  let noKeychain = $state<string | null>(null);
  let stop = false;

  onMount(async () => {
    noKeychain = await invoke<string | null>('secrets_status').catch(String);
  });

  const all = $derived(look.found ? rows(look.found) : []);
  const ticked = (r: (typeof all)[number]) => changed[r.kind] ?? r.on;
  const names = $derived(passwords && look.found ? look.found.secrets.map((s) => s.name).filter((n) => !not[n]) : []);
  const some = $derived(all.some(ticked) || names.length > 0);

  async function again() {
    error = '';
    done = null;
    busy = 'Looking…';
    await onlook().catch((e) => (error = String(e)));
    busy = '';
  }

  async function take() {
    error = '';
    done = null;
    stop = false;
    const wanted = [...names];
    busy = 'Importing…';
    try {
      const what = Object.fromEntries(all.filter(ticked).map((r) => [r.kind, true]));
      const report = await invoke<Report>('skein_take', { what });
      ontaken();
      if (report.themes?.added) await emit(SCHEMES_CHANGED);
      const out = lines(report);
      const got: { name: string; got: TakenSecret | 'no' }[] = [];
      for (const [i, name] of wanted.entries()) {
        if (stop) break;
        busy = `Password ${i + 1} of ${wanted.length}: ${name}`;
        got.push({ name, got: await invoke<TakenSecret>('skein_take_secret', { name }).catch((): 'no' => 'no') });
      }
      if (wanted.length) out.push(secretLine(got, wanted.length));
      done = out;
    } catch (e) {
      error = String(e);
    }
    busy = '';
  }
</script>

<div class="skein-import">
  <SettingsSection title="Import from Skein" columns={1}>
    <p class="lead">
      Skein was used on this computer (<span class="tk-mono">{look.folder}</span>). Its files are only read, never changed, and what
      Kairo has already stays as it is.
    </p>
    {#if done}
      <ul class="report" role="status">
        {#each done as l (l.label)}
          <li>
            <b>{l.label}:</b> {l.what}
            {#if l.left.length}
              <ul>{#each l.left as x, i (i)}<li>{x}</li>{/each}</ul>
            {/if}
          </li>
        {:else}
          <li>There was nothing to take.</li>
        {/each}
      </ul>
      <div class="buttons"><button class="tk-btn" onclick={again}>Import More…</button></div>
    {:else if look.open}
      <p>Skein is open. Quit it first, so that its files hold still.</p>
      <div class="buttons"><button class="tk-btn" disabled={!!busy} onclick={again}>Look Again</button></div>
    {:else if look.found}
      {#each all as r (r.kind)}
        <SettingRow label={r.label} for="skein-{r.kind}">
          <span class="value">{r.what}</span>
          <input id="skein-{r.kind}" type="checkbox" checked={ticked(r)} disabled={!!busy} onchange={(e) => (changed[r.kind] = e.currentTarget.checked)} />
        </SettingRow>
      {/each}
      {#if look.found.secrets.length}
        <SettingRow
          label="Passwords"
          for="skein-passwords"
          hint={noKeychain
            ? `Not possible: ${noKeychain}`
            : `${isMac ? 'macOS asks for each one: type the password you log in to this Mac with, then choose Allow. ' : ''}One you leave out is asked for at the next login.`}
        >
          <span class="value">{look.found.secrets.length} {look.found.secrets.length === 1 ? 'name' : 'names'}</span>
          <input id="skein-passwords" type="checkbox" bind:checked={passwords} disabled={!!busy || !!noKeychain} />
        </SettingRow>
        {#if passwords}
          <ul class="names">
            {#each look.found.secrets as s (s.name)}
              <li>
                <label>
                  <input type="checkbox" checked={!not[s.name]} disabled={!!busy} onchange={(e) => (not[s.name] = !e.currentTarget.checked)} />
                  <span class="tk-mono">{s.name}</span>
                </label>
                <span class="value">{s.uses.join(', ')}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
      {#if look.found.problems.length}
        <p>Skein cannot read these, so they stay behind:</p>
        <ul class="report">{#each look.found.problems as p, i (i)}<li>{p}</li>{/each}</ul>
      {/if}
      <p class="value">
        Not taken: open tabs, the layout and the histories. Letting Kairo write <span class="tk-mono">~/.ssh/config</span> is a switch
        of its own, on this page.
      </p>
      <div class="buttons">
        {#if busy}<span class="value" role="status">{busy}</span>{/if}
        {#if busy.startsWith('Password')}<button class="tk-btn" onclick={() => (stop = true)}>Skip the Rest</button>{/if}
        <button class="tk-btn tk-primary" disabled={!!busy || !some} onclick={take}>Import</button>
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </SettingsSection>
</div>

<style>
  .skein-import {
    max-width: 680px;
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-secondary);
  }
  .lead {
    margin-top: 0;
    overflow-wrap: anywhere;
  }
  .report,
  .names {
    margin: 6px 0;
    padding-left: 18px;
    overflow-wrap: anywhere;
  }
  .names {
    list-style: none;
  }
  .names li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .names label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .report b {
    color: var(--text-primary);
    font-weight: 600;
  }
  .buttons {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px;
  }
  .error {
    color: var(--group-prod);
  }
</style>
