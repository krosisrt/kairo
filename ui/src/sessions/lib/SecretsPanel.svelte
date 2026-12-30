<script lang="ts">
  /**
   * Secrets (DESIGN §8): stored in the OS keychain under the service "skein"; skein's files hold
   * only their names. A value is never shown again: it can be replaced or deleted.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { confirmAction } from './dialog';

  let status = $state<string | null>(null);
  let loaded = $state(false);
  let name = $state('');
  let value = $state('');
  let message = $state('');
  let error = $state('');

  /** What is stored: the names only, each with what uses it (null: not known, hosts.toml does not read). */
  let stored = $state<{ name: string; uses: string[] | null }[]>([]);

  const validName = $derived(/^[A-Za-z0-9._@-]{1,128}$/.test(name));

  onMount(async () => {
    try {
      status = await invoke<string | null>('secrets_status');
    } catch (e) {
      status = String(e);
    }
    loaded = true;
    if (!status) await list();
  });

  async function list() {
    try {
      stored = await invoke<typeof stored>('secrets_names');
    } catch (e) {
      error = `The names can't be listed: ${e}`;
    }
  }

  async function run(what: () => Promise<string>) {
    message = '';
    error = '';
    try {
      message = await what();
    } catch (e) {
      error = String(e);
    }
  }

  const store = () =>
    run(async () => {
      await invoke('secret_set', { name, value });
      value = '';
      await list();
      return `Stored “${name}”.`;
    });
  const check = () => run(async () => ((await invoke<boolean>('secret_exists', { name })) ? `“${name}” is stored.` : `No secret named “${name}”.`));
  const remove = (which: string) =>
    run(async () => {
      if (!(await confirmAction('Delete secret', `Delete the secret “${which}” from the keychain?`, 'Delete'))) return '';
      await invoke('secret_delete', { name: which });
      await list();
      return `Deleted “${which}”.`;
    });
</script>

<div class="secrets">
  {#if !loaded}
    <p class="hint">Checking the keychain…</p>
  {:else if status}
    <p class="error">Secrets are off: {status}</p>
    <p class="hint">Kairo keeps secrets only in the OS keychain (on Linux, a Secret Service such as GNOME Keyring or KWallet); nothing falls back to a file.</p>
  {:else}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        if (validName && value) void store();
      }}
    >
      <label>Name <input bind:value={name} placeholder="a name, such as prod-sudo" spellcheck="false" autocomplete="off" /></label>
      <label>Value <input type="password" bind:value autocomplete="off" /></label>
      <div class="buttons">
        <button type="submit" class="primary" disabled={!validName || !value}>Store</button>
        <button type="button" disabled={!validName} onclick={check}>Is it stored?</button>
        <button type="button" disabled={!validName} onclick={() => remove(name)}>Delete</button>
      </div>
    </form>
    {#if name && !validName}<p class="error">A name is letters, digits, . _ - and @.</p>{/if}
    {#if message}<p class="ok">{message}</p>{/if}
    {#if error}<p class="error">{error}</p>{/if}
    {#if stored.length}
      <h3 class="tk-settings-h">Stored</h3>
      <ul class="stored">
        {#each stored as s (s.name)}
          <li>
            <code>{s.name}</code>
            <span class="uses">{!s.uses ? 'Uses not known: hosts.toml cannot be read' : s.uses.length ? `Used by ${s.uses.join(', ')}` : s.name.startsWith('key-') ? 'No host uses it; it may be for an address you typed' : 'Not used'}</span>
            <button type="button" aria-label="Delete {s.name}" onclick={() => remove(s.name)}>Delete</button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  <h3 class="tk-settings-h">Where secrets are used</h3>
  <ul class="hint">
    <li>
      <b>Login:</b> <code>login_secret = "name"</code> in <code>hosts.toml</code> has a password or key passphrase prompt answered
      from the keychain, once per connection. For a folder or for every host it stays in the file, and answers for each host there
      that has none of its own. For one host, Kairo moves it into the host list. Host-key questions always ask you.
    </li>
    <li>
      <b>Prompts in a dialog:</b> <code>prompts = "dialog"</code> shows ssh's prompts in Kairo's dialog, with “Remember in the
      keychain”. A password is stored as <code>login-&lt;host&gt;</code>, with a number after it if another host’s has that name; a passphrase as <code>key-&lt;host&gt;</code>.
    </li>
    <li><b>Macros:</b> <code>{'{{secret:name}}'}</code> sends a secret; the first time in each terminal it asks. Kairo neither shows nor logs it; if the program prints it, the screen and the log have it.</li>
  </ul>
</div>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: grid;
    grid-template-columns: 60px 1fr;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-tertiary);
  }
  input {
    height: 22px;
    padding: 0 8px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font: inherit;
    font-size: 12px;
  }
  .buttons {
    display: flex;
    gap: 6px;
    margin-left: 68px;
  }
  button {
    min-height: 22px;
    padding: 0 12px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font: inherit;
    font-size: 12px;
  }
  button.primary {
    background: var(--accent);
    color: var(--on-accent);
    border-color: var(--accent);
  }
  button:disabled {
    opacity: 0.5;
  }
  .secrets h3 {
    margin-top: 20px;
  }
  .stored {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
  }
  .stored li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 0;
  }
  .stored .uses {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    color: var(--text-tertiary);
  }
  .hint {
    font-size: 12px;
    color: var(--text-tertiary);
    line-height: 1.5;
  }
  ul.hint {
    padding-left: 18px;
  }
  .error {
    font-size: 12px;
    color: var(--group-prod);
  }
  .ok {
    font-size: 12px;
    color: var(--text-tertiary);
  }
</style>
