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

  /** What is stored: the names only. */
  let stored = $state<string[]>([]);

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
      stored = await invoke<string[]>('secrets_names');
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
      <h3>Stored</h3>
      <ul class="stored">
        {#each stored as s (s)}
          <li><code>{s}</code> <button type="button" aria-label="Delete {s}" onclick={() => remove(s)}>Delete</button></li>
        {/each}
      </ul>
    {/if}
  {/if}

  <h3>Where secrets are used</h3>
  <ul class="hint">
    <li>
      <b>Login:</b> a host with <code>login_secret = "name"</code> in <code>hosts.toml</code> gets its password or key passphrase
      prompt answered from the keychain, once per connection. Host-key questions always ask you.
    </li>
    <li>
      <b>Prompts in a dialog:</b> <code>prompts = "dialog"</code> shows ssh's prompts in Kairo's dialog, with “Remember in the
      keychain” (stored as <code>login-&lt;host&gt;</code>, a passphrase as <code>key-&lt;host&gt;</code>).
    </li>
    <li><b>Macros:</b> <code>{'{{secret:name}}'}</code> sends a secret; the first time in each terminal it asks. Kairo neither shows nor logs it; if the program prints it, the screen and the log have it.</li>
  </ul>
</div>

<style>
  .secrets {
    max-width: 620px;
  }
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
  h3 {
    margin: 24px 0 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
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
