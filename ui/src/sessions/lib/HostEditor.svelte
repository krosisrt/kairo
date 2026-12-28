<script lang="ts">
  /**
   * New SSH host, or a host's ssh fields edited (SKEIN-40, docs/connections/PLAN.md; mockup
   * docs/mockups/Connections.html). A new host is kept in Skein and ~/.ssh/config (its block
   * written into config.d/skein.conf: D6, the exact change shown as a diff to confirm first) or
   * in Skein only (run with its fields as -o options, written nowhere). A Skein-only host is
   * saved at once; a host whose block is in the config goes through the diff, as before.
   * SKEIN-46 adds the other kinds, always Skein's: mosh (the same fields, run by mosh), a local
   * shell profile and a command. SKEIN-68 adds PostgreSQL (its password goes to the keychain) and
   * SQLite files; Test connects with the fields as they are.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Combobox, Segmented } from '@krosis/theme-kit/svelte';
  import {
    blockLines,
    commandLine,
    freeName,
    envText,
    ftpUrl,
    hosts,
    isDatabase,
    joinWords,
    parseEnv,
    pgTls,
    pgUrl,
    runsText,
    splitWords,
    type CommandParams,
    type FtpParams,
    type Host,
    type Kind,
    type LocalParams,
    type PgParams,
    type SqliteParams,
    type SshFields,
  } from './hosts.svelte';
  import { asDbError, errorText, took, type About } from './databases';
  import { isLink, readLink } from './jdbc';

  let {
    host = null,
    like = null,
    initialKind = 'ssh',
    initialFolder = null,
    onclose,
  }: { host?: Host | null; /** The host a new one starts as a duplicate of (OCU-104). */ like?: Host | null; initialKind?: Kind; /** A new host's folder (New Host Here…). */ initialFolder?: string | null; onclose: () => void } = $props();

  const FIELDS = [
    { key: 'HostName', field: 'hostName', label: 'Address', placeholder: '10.0.0.5 or box.example.net' },
    { key: 'User', field: 'user', label: 'User', placeholder: 'as ssh decides' },
    { key: 'Port', field: 'port', label: 'Port', placeholder: '22' },
    { key: 'IdentityFile', field: 'identityFile', label: 'Key', placeholder: '~/.ssh/id_ed25519' },
    { key: 'ProxyJump', field: 'proxyJump', label: 'Via (jump host)', placeholder: 'bastion' },
  ] as const;

  /** Skein's own host: every field saved in Skein, no diff. */
  const own = $derived(host?.owner === 'skein');
  const KEEP = [
    { value: 'config', label: 'Kairo and ~/.ssh/config' },
    { value: 'skein', label: 'Kairo only' },
  ] as const;
  const KINDS = [
    { value: 'ssh', label: 'SSH' },
    { value: 'mosh', label: 'mosh' },
    { value: 'local', label: 'Local Shell' },
    { value: 'command', label: 'Command' },
    { value: 'ftp', label: 'FTP' },
    { value: 'postgres', label: 'PostgreSQL' },
    { value: 'sqlite', label: 'SQLite' },
  ] as const;
  /** FTP's security (SKEIN-41; owner 2026-12-15: plain FTP offered, with a warning). */
  const SECURITY = [
    { value: 'explicit', label: 'FTPS' },
    { value: 'implicit', label: 'FTPS, implicit' },
    { value: 'none', label: 'FTP, unencrypted' },
  ] as const;
  /** A database's encryption (SKEIN-68, docs/postgres/PROPOSAL.md). */
  const PG_TLS = [
    { value: 'require', label: 'Required' },
    { value: 'prefer', label: 'When offered' },
    { value: 'off', label: 'Off' },
  ] as const;
  let kind = $state<Kind>('ssh');
  /** A local shell's fields, and a command's (the command line as typed). */
  let shell = $state('');
  let shellArgs = $state('');
  let cmdLine = $state('');
  let cwd = $state('');
  let envLines = $state('');
  /** A file host's fields (FTP, SKEIN-41). */
  let ftpHost = $state('');
  let ftpPort = $state('');
  let ftpUser = $state('');
  let ftpTls = $state<FtpParams['tls']>('explicit');
  let ftpPassive = $state(true);
  let ftpStart = $state('');
  let ftpLatin1 = $state(false);
  /** A PostgreSQL host's fields (SKEIN-68). */
  let pgVia = $state('');
  let pgHost = $state('');
  let pgPort = $state('');
  let pgDatabase = $state('');
  let pgUser = $state('');
  let pgPassword = $state('');
  /** One is in the keychain already. */
  let pgHasPassword = $state(false);
  /** Chosen by the user; until then what the way there asks for. */
  let pgTlsChosen = $state<NonNullable<PgParams['tls']> | null>(null);
  /** A SQLite host's file; the history is asked for both databases. */
  let liteFile = $state('');
  let keepsHistory = $state(true);
  const pgTlsNow = $derived(pgTlsChosen ?? pgTls(pgVia));
  /** The hosts a database can be reached through. */
  const sshHosts = $derived(hosts.list.hosts.filter((h) => (h.kind ?? 'ssh') === 'ssh').map((h) => h.alias));
  const initial: Record<string, string> = {};
  let name = $state('');
  let folder = $state('');
  let values = $state<Record<string, string>>({});
  /** Where a new host is kept (decision 2: the config while writing is on, Skein otherwise). */
  let keep = $state<'config' | 'skein'>('skein');
  let plan = $state<{ id: number; diff: string; files: string[] } | null>(null);
  let error = $state('');
  let busy = $state(false);
  let first: HTMLInputElement | undefined = $state();

  const folders = $derived(hosts.folderNames());

  onMount(() => {
    // A duplicate's form is filled as the original's own, and saved as a new host's.
    const from = host ?? like;
    if (from) {
      for (const f of FIELDS) {
        const v = from.options.find(([k]) => k.toLowerCase() === f.key.toLowerCase())?.[1] ?? '';
        initial[f.key] = v;
      }
      // A block without an address is reached by its name, which the duplicate's is not.
      if (!host && !initial.HostName) initial.HostName = from.hostName ?? from.alias;
      values = { ...initial };
      name = host ? from.alias : freeName(from.alias, hosts.list.hosts.flatMap((h) => [h.alias, ...h.aliases]));
      folder = from.group ?? '';
      kind = from.kind ?? 'ssh';
      if (!host) keep = from.owner === 'skein' || !hosts.writes ? 'skein' : 'config';
      if (kind === 'local') {
        const p = (from.params ?? {}) as LocalParams;
        shell = p.shell ?? '';
        shellArgs = p.args ? joinWords(p.args) : '';
        cwd = p.cwd ?? '';
        envLines = envText(p.env);
      } else if (kind === 'ftp') {
        const p = (from.params ?? { host: '', user: '', tls: 'explicit' }) as FtpParams;
        ftpHost = p.host ?? '';
        ftpPort = p.port ? String(p.port) : '';
        ftpUser = p.user ?? '';
        ftpTls = p.tls ?? 'explicit';
        ftpPassive = p.passive !== false;
        ftpStart = p.start ?? '';
        ftpLatin1 = p.encoding === 'latin1';
      } else if (kind === 'postgres') {
        const p = (from.params ?? { host: '', user: '' }) as PgParams;
        pgVia = p.via ?? '';
        pgHost = p.host ?? '';
        pgPort = p.port ? String(p.port) : '';
        pgDatabase = p.database ?? '';
        pgUser = p.user ?? '';
        pgTlsChosen = p.tls ?? null;
        keepsHistory = p.history !== false;
        if (host) void invoke<boolean>('db_has_password', { id: host.id }).then((has) => (pgHasPassword = has), () => {});
      } else if (kind === 'sqlite') {
        const p = (from.params ?? { file: '' }) as SqliteParams;
        liteFile = p.file ?? '';
        keepsHistory = p.history !== false;
      } else if (kind === 'command') {
        const p = (from.params ?? { program: '' }) as CommandParams;
        cmdLine = joinWords([p.program, ...(p.args ?? [])].filter((w, i) => i > 0 || !!w));
        cwd = p.cwd ?? '';
        envLines = envText(p.env);
      }
    } else {
      kind = initialKind;
      folder = initialFolder ?? '';
      keep = hosts.writes ? 'config' : 'skein';
    }
    first?.focus();
    if (like) first?.select();
  });

  function fields(): SshFields {
    const v = (k: string) => (values[k] ?? '').trim() || null;
    const port = v('Port');
    return { hostName: v('HostName'), user: v('User'), port: port ? Number(port) : null, identityFile: v('IdentityFile'), proxyJump: v('ProxyJump') };
  }

  /** A file host's fields from the form (SKEIN-41); passwords are never here (asked when it
   *  connects, kept in the keychain if asked to). */
  function ftpParams(): FtpParams {
    const port = ftpPort.trim();
    return {
      host: ftpHost.trim(),
      port: port ? Number(port) : ftpTls === 'implicit' ? 990 : 21,
      user: ftpUser.trim(),
      tls: ftpTls,
      passive: ftpPassive,
      start: ftpStart.trim() || null,
      encoding: ftpLatin1 ? 'latin1' : null,
    };
  }

  /** A database's fields from the form; its password is never among them. */
  function pgParams(): PgParams {
    const port = pgPort.trim();
    return {
      host: pgHost.trim(),
      port: port ? Number(port) : null,
      database: pgDatabase.trim() || null,
      user: pgUser.trim(),
      tls: pgTlsNow,
      via: pgVia.trim() || null,
      history: keepsHistory,
    };
  }
  // ----- A link pasted (OCU-103) -----
  let link = $state('');
  let linkSaid = $state.raw<{ ok: boolean; text: string } | null>(null);
  /** The password that came with the last link: it is not for the server of the next one. */
  let linkPassword = '';
  /** A link named another server than the one saved. The password kept for that one is not sent to it, as an
   *  imported host with a new address loses its login. */
  let linked = $state(false);
  const elsewhere = $derived.by(() => {
    if (!linked || !host || kind !== 'postgres') return false;
    const was = host.params as PgParams;
    return pgHost.trim() !== was.host || (Number(pgPort) || 5432) !== (was.port ?? 5432);
  });
  /** Fills the fields from a link, and empties its field, also when it cannot be read: it may hold a password. */
  function useLink(text: string) {
    link = '';
    try {
      const l = readLink(text);
      if (l.host) pgHost = l.host;
      pgPort = l.port ? String(l.port) : '';
      pgDatabase = l.database ?? '';
      if (l.user) pgUser = l.user;
      if (l.password || pgPassword === linkPassword) pgPassword = l.password ?? '';
      linkPassword = l.password ?? '';
      linked = true;
      if (l.tls) pgTlsChosen = l.tls;
      if (!host && !made && !name.trim()) {
        const word = (l.database ?? l.host ?? '').replace(/[^\p{L}\p{N}._-]+/gu, '-').replace(/^-+|-+$/g, '');
        if (word) name = freeName(word, hosts.list.hosts.flatMap((h) => [h.alias, ...h.aliases]));
      }
      linkSaid = {
        ok: true,
        text: `Filled in from the link${l.password ? ', its password too' : ''}.${l.unused.length ? ` Not used: ${l.unused.join(', ')}.` : ''}`,
      };
    } catch (e) {
      linkSaid = { ok: false, text: e instanceof Error ? e.message : String(e) };
    }
  }
  function pasteLink(e: ClipboardEvent) {
    const text = e.clipboardData?.getData('text/plain') ?? '';
    if (!isLink(text)) return;
    e.preventDefault();
    useLink(text);
  }
  const databaseParams = (): PgParams | SqliteParams => (kind === 'sqlite' ? { file: liteFile.trim(), history: keepsHistory } : pgParams());

  async function pickFile() {
    try {
      liteFile = (await invoke<string | null>('db_pick_file')) ?? liteFile;
    } catch (e) {
      error = String(e);
    }
  }

  // ----- Test (SKEIN-68): connects with the fields as they are, and keeps nothing -----
  let testing = $state(false);
  let tested = $state.raw<{ ok: boolean; text: string } | null>(null);
  /** A certificate trusted during a test, kept with the host once it is saved. */
  let pin = $state<string | null>(null);
  $effect(() => {
    // Other fields, another answer.
    void [kind, liteFile, pgVia, pgHost, pgPort, pgDatabase, pgUser, pgPassword, pgTlsNow];
    tested = null;
  });
  $effect(() => {
    void [pgVia, pgHost, pgPort];
    pin = null;
  });
  async function test() {
    error = checkDatabase();
    if (error) return;
    testing = true;
    tested = null;
    try {
      const r = await invoke<{ about: About; elapsedMs: number; pin: string | null }>('db_test', {
        name: name.trim(),
        kind,
        params: databaseParams(),
        password: pgPassword || null,
        id: elsewhere ? null : (host?.id ?? made),
      });
      pin = r.pin ?? pin;
      tested = { ok: true, text: `${kind === 'sqlite' ? 'Opened with' : 'Connected to'} ${r.about.server}, ${took(r.elapsedMs)}${r.about.protection.text ? `: ${r.about.protection.text}` : ''}.` };
    } catch (e) {
      tested = { ok: false, text: errorText(asDbError(e)) };
    } finally {
      testing = false;
    }
  }
  /** The host was saved but its password was not: saving again must not add it twice. */
  let made = $state<string | null>(null);
  /** Saves a database host, then its password and certificate where they belong (D8). */
  async function saveDatabase() {
    const fields = { name: name.trim(), folder: folder.trim(), params: databaseParams() };
    let id = host?.id ?? made;
    if (id && elsewhere) {
      await invoke('db_keep', { id, password: null, pin: null, forget: true });
      pgHasPassword = false;
    }
    if (id) await invoke('conn_update', { edit: { id, ...fields } });
    else made = id = await invoke<string>('conn_create', { host: { ...fields, folder: fields.folder || null, kind }, like: like?.alias ?? null });
    if (kind === 'postgres' && (pgPassword || pin)) {
      try {
        await invoke('db_keep', { id, password: pgPassword || null, pin });
      } catch (e) {
        throw new Error(`The host is saved, but not all of it: ${e}`);
      }
    }
    onclose();
  }

  /** A local shell's, a command's, a file host's or a database's fields from the form; throws on
   *  a bad environment line. */
  function params(): LocalParams | CommandParams | FtpParams | PgParams | SqliteParams {
    if (kind === 'ftp') return ftpParams();
    if (isDatabase(kind)) return databaseParams();
    const env = parseEnv(envLines);
    if (kind === 'command') {
      const [program = '', ...args] = splitWords(cmdLine);
      return { program, args, cwd: cwd.trim() || null, env };
    }
    const args = shellArgs.trim() ? splitWords(shellArgs) : null;
    return { shell: shell.trim() || null, args, cwd: cwd.trim() || null, env };
  }

  const preview = $derived.by(() => {
    void values.HostName;
    if (kind === 'ftp') {
      const p = ftpParams();
      return `${ftpUrl(p)}\n  ${p.passive ? 'passive' : 'active'} mode, names in ${p.encoding === 'latin1' ? 'Latin-1' : 'UTF-8'}`;
    }
    if (kind === 'postgres') {
      const p = pgParams();
      return `${pgUrl(p)}\n  ${p.via ? `through ${p.via}` : 'directly'}`;
    }
    if (kind === 'sqlite') return `${liteFile.trim() || '<file>'}\n  opened read-only`;
    const f = fields();
    if (kind === 'mosh') {
      const ssh = commandLine('', f).replace(/ <name>$/, '');
      return `mosh --ssh="${ssh}" -- ${name.trim() || '<name>'}`;
    }
    if (kind === 'local' || kind === 'command') {
      try {
        const p = params() as LocalParams | CommandParams;
        const c = p as CommandParams;
        // No program typed yet: its place named, not quoted.
        const runs =
          kind === 'command' ? (c.program ? runsText(kind, c) : ['<program>', joinWords(c.args ?? [])].filter(Boolean).join(' ')) : runsText(kind, { ...p, cwd: null });
        const env = Object.entries(p.env ?? {}).map(([k, v]) => `${k}=${joinWords([v])}`);
        return [...env, runs].join(' ') + `\n  in ${p.cwd || '~'}`;
      } catch (e) {
        return String(e instanceof Error ? e.message : e);
      }
    }
    return keep === 'config' ? blockLines(name || '<name>', f).join('\n') : commandLine(name, f);
  });

  function checkPort(typed: string): string {
    const p = typed.trim();
    return p && (!/^\d{1,5}$/.test(p) || Number(p) < 1 || Number(p) > 65535) ? 'The port is a number up to 65535.' : '';
  }
  function checkDatabase(): string {
    if (kind === 'sqlite') return !liteFile.trim() ? 'The file is needed.' : /^(\/|~\/)/.test(liteFile.trim()) ? '' : 'The file needs its whole path, from / or ~.';
    if (!pgHost.trim() || (/\s/.test(pgHost.trim()) && !pgHost.trim().startsWith('/'))) return 'The server is needed: a name or an address, or the folder of its socket.';
    if (!pgHost.trim().startsWith('/') && /[/@]/.test(pgHost)) return 'The server is a name or an address. A link goes into the field Link.';
    if (!pgUser.trim()) return 'The user is needed: the database role to log in as.';
    return checkPort(pgPort);
  }

  function check(): string {
    const port = (values.Port ?? '').trim();
    if (port && (!/^\d{1,5}$/.test(port) || Number(port) > 65535)) return 'The port is a number up to 65535.';
    if (!host || own) {
      if (!name.trim()) return 'Give it a name: what it is listed and opened by.';
      if (/\s/.test(name.trim())) return 'A name is one word.';
      if ((kind === 'ssh' || kind === 'mosh') && !(values.HostName ?? '').trim()) return 'The address is needed.';
      if (kind === 'command' && !splitWords(cmdLine)[0]) return 'Type the command: a program and its arguments.';
      if (kind === 'ftp') {
        if (!ftpHost.trim() || /\s/.test(ftpHost.trim())) return 'The address is needed: a name or an IP, one word.';
        if (!ftpUser.trim()) return 'The user is needed (anonymous for an anonymous login).';
        return checkPort(ftpPort);
      }
      if (isDatabase(kind)) return checkDatabase();
    }
    return '';
  }

  async function turnOnWriting() {
    error = '';
    try {
      await invoke('ssh_write_enable', { on: true });
      hosts.writes = true;
    } catch (e) {
      error = String(e);
    }
  }

  /** The block's lines changed in the form, for a host in the ssh config. */
  const lineEdits = $derived(
    FIELDS.filter((f) => (values[f.key] ?? '').trim() !== (initial[f.key] ?? '').trim()).map((f): [string, string | null] => [
      f.key,
      (values[f.key] ?? '').trim() || null,
    ]),
  );
  /** The folder is Skein's to keep, for a host of the ssh config too (SKEIN-60, SKEIN-62): saved
   *  with no diff. */
  const folderMoved = $derived(!!host?.id && folder.trim() !== (host.group ?? ''));
  async function saveFolder() {
    if (host && folderMoved) await invoke('conn_update', { edit: { id: host.id, folder: folder.trim() } });
  }

  async function submit() {
    error = check();
    if (error) return;
    busy = true;
    try {
      if (isDatabase(kind)) await saveDatabase();
      else if (!host && kind !== 'ssh') {
        const body = kind === 'mosh' ? { ssh: fields() } : { params: params() };
        await invoke('conn_create', { host: { name: name.trim(), folder: folder.trim() || null, kind, ...body }, like: like?.alias ?? null });
        onclose();
      } else if (!host) {
        if (keep === 'skein') {
          await invoke('conn_create', { host: { name: name.trim(), folder: folder.trim() || null, ssh: fields() }, like: like?.alias ?? null });
          onclose();
        } else {
          const f = fields();
          plan = await invoke('ssh_plan_add', {
            host: {
              alias: name.trim(),
              hostName: f.hostName ?? '',
              user: f.user,
              port: f.port,
              identityFile: f.identityFile,
              proxyJump: f.proxyJump,
            },
            folder: folder.trim() || null,
            like: like?.alias ?? null,
          });
        }
      } else if (own) {
        const body = kind === 'local' || kind === 'command' || kind === 'ftp' ? { params: params() } : { ssh: fields() };
        await invoke('conn_update', {
          edit: { id: host.id, name: name.trim(), folder: folder.trim(), ...body },
        });
        onclose();
      } else {
        if (lineEdits.length === 0) {
          if (!folderMoved) {
            error = 'Nothing changed.';
            return;
          }
          await saveFolder();
          onclose();
          return;
        }
        plan = await invoke('ssh_plan_edit', { alias: host.alias, edits: lineEdits });
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function write() {
    if (!plan) return;
    busy = true;
    error = '';
    try {
      await invoke('ssh_apply', { id: plan.id });
      plan = null;
      await saveFolder();
      onclose();
    } catch (e) {
      error = String(e);
      plan = null; // the plan is used up: review again
    } finally {
      busy = false;
    }
  }

  function back() {
    if (plan) void invoke('ssh_plan_drop', { id: plan.id }).catch(() => {});
    plan = null;
  }

  function cancel() {
    back();
    onclose();
  }

  /** What a duplicate does not take over: said, as it would be missed later. */
  const leftBehind = $derived.by(() => {
    if (!like) return '';
    const known = FIELDS.map((f) => f.key.toLowerCase());
    const lines = [...new Set(like.options.map(([k]) => k).filter((k) => !known.includes(k.toLowerCase())))];
    return [
      kind === 'postgres' || kind === 'ftp' ? 'A kept password is not copied.' : '',
      lines.length ? `Not copied from its block in the ssh config: ${lines.join(', ')}.` : '',
    ]
      .filter(Boolean)
      .join(' ');
  });
  const title = $derived(like ? `Duplicate ${like.alias}` : !host ? 'New Connection' : own ? `Edit ${host.alias}` : `Edit ${host.alias} in the ssh config`);
  const needsWriting = $derived((!host && kind === 'ssh' && keep === 'config') || (!!host && !own && !(folderMoved && lineEdits.length === 0)));
  const sshLike = $derived(kind === 'ssh' || kind === 'mosh');
</script>

{#snippet history()}
  <div class="keep">
    <span>Options</span>
    <label class="kind"><input type="checkbox" bind:checked={keepsHistory} /> Keep a query history on this computer</label>
  </div>
  <div class="keep">
    <span></span>
    <div class="test">
      <button type="button" class="tk-btn" disabled={testing || busy} onclick={test}>{testing ? 'Testing…' : 'Test'}</button>
      {#if tested}
        <span class:error={!tested.ok} role="status">{tested.text}</span>
      {/if}
    </div>
  </div>
{/snippet}

<div class="modal-back tk-backdrop">
  <div class="modal tk-dialog-box" role="dialog" aria-modal="true" aria-labelledby="host-editor-title">
    <h2 id="host-editor-title">{title}</h2>
    {#if !plan}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {#if !host && !like}
          <div class="keep">
            <span>Kind</span>
            <!-- Seven kinds: radios (theme-kit STYLE "Controls": Segmented for 2-4). -->
            <div class="kinds" role="radiogroup" aria-label="Kind">
              {#each KINDS as k (k.value)}
                <label class="kind"><input type="radio" name="kind" value={k.value} bind:group={kind} /> {k.label}</label>
              {/each}
            </div>
          </div>
        {/if}
        {#if !host || own}
          <label>
            <span>Name</span>
            <input bind:this={first} bind:value={name} placeholder={kind === 'local' ? 'work' : kind === 'command' ? 'web-pod' : kind === 'ftp' ? 'nas-ftp' : kind === 'postgres' ? 'shop-db' : kind === 'sqlite' ? 'metrics' : 'web-1'} spellcheck="false" autocomplete="off" />
          </label>
        {:else}
          <p class="where">{host.file}:{host.line}</p>
        {/if}
        {#if sshLike}
          {#each FIELDS as f, i (f.key)}
            <label>
              <span>{f.label}</span>
              {#if host && !own && i === 0}
                <input bind:this={first} bind:value={values[f.key]} placeholder={f.placeholder} spellcheck="false" autocomplete="off" />
              {:else}
                <input bind:value={values[f.key]} placeholder={f.placeholder} spellcheck="false" autocomplete="off" />
              {/if}
            </label>
          {/each}
        {:else if kind === 'ftp'}
          <label>
            <span>Address</span>
            <input bind:value={ftpHost} placeholder="nas.local or 10.20.0.12" spellcheck="false" autocomplete="off" />
          </label>
          <div class="keep">
            <span>Security</span>
            <Segmented label="Security" options={SECURITY} bind:value={ftpTls} />
          </div>
          {#if ftpTls === 'none'}
            <p class="warn">Plain FTP sends the password and the files unencrypted: anyone on the network can read them. Use it only for a device that speaks nothing else.</p>
          {/if}
          <label>
            <span>Port</span>
            <input bind:value={ftpPort} placeholder={ftpTls === 'implicit' ? '990' : '21'} spellcheck="false" autocomplete="off" />
          </label>
          <label>
            <span>User</span>
            <input bind:value={ftpUser} placeholder="backup" spellcheck="false" autocomplete="off" />
          </label>
          <label>
            <span>Start folder</span>
            <input bind:value={ftpStart} placeholder="the login folder" spellcheck="false" autocomplete="off" />
          </label>
          <div class="keep">
            <span>Options</span>
            <div class="opts">
              <label class="kind"><input type="checkbox" bind:checked={ftpPassive} /> Passive mode</label>
              <label class="kind"><input type="checkbox" bind:checked={ftpLatin1} /> Latin-1 names (old servers)</label>
            </div>
          </div>
        {:else if kind === 'postgres'}
          <label>
            <span>Link</span>
            <input
              bind:value={link}
              placeholder="paste jdbc:postgresql://… to fill in the rest"
              spellcheck="false"
              autocomplete="off"
              onpaste={pasteLink}
              onchange={() => link.trim() && useLink(link)}
              onkeydown={(e) => {
                if (e.key !== 'Enter' || e.isComposing || !link.trim()) return;
                e.preventDefault();
                useLink(link);
              }}
            />
          </label>
          {#if linkSaid}<p class="said" class:error={!linkSaid.ok} role="status">{linkSaid.text}</p>{/if}
          <label class="folder">
            <span>Connect through</span>
            <Combobox bind:value={pgVia} options={sshHosts} none="Directly" placeholder="directly" />
          </label>
          <div class="keep">
            <span>Server</span>
            <div class="server">
              <input bind:value={pgHost} onpaste={pasteLink} placeholder={pgVia ? `localhost, as ${pgVia} sees it` : 'db.example.net'} aria-label="Server" spellcheck="false" autocomplete="off" />
              <input class="port" bind:value={pgPort} placeholder="5432" aria-label="Port" spellcheck="false" autocomplete="off" />
            </div>
          </div>
          <label>
            <span>Database</span>
            <input bind:value={pgDatabase} placeholder={pgUser.trim() || 'as the user'} spellcheck="false" autocomplete="off" />
          </label>
          <label>
            <span>User</span>
            <input bind:value={pgUser} placeholder="app" spellcheck="false" autocomplete="off" />
          </label>
          <label>
            <span>Password</span>
            <input type="password" bind:value={pgPassword} placeholder={pgHasPassword && !elsewhere ? 'kept in the keychain' : 'asked when it connects'} autocomplete="off" />
          </label>
          <div class="keep">
            <span>Encryption (TLS)</span>
            <Segmented label="Encryption" options={PG_TLS} bind:value={() => pgTlsNow, (v) => (pgTlsChosen = v)} />
          </div>
          {#if !pgVia.trim() && !pgHost.trim().startsWith('/') && pgTlsNow !== 'require'}
            <p class="warn">
              {pgTlsNow === 'off'
                ? 'The password, the queries and the rows travel unencrypted: anyone on the network can read them.'
                : 'If the server offers no encryption, everything travels unencrypted. If it does, its certificate is not checked.'}
            </p>
          {/if}
          {@render history()}
        {:else if kind === 'sqlite'}
          <div class="keep">
            <span>File</span>
            <div class="file">
              <input bind:value={liteFile} placeholder="~/data/metrics.db" aria-label="File" spellcheck="false" autocomplete="off" />
              <button type="button" class="tk-btn" onclick={pickFile}>Choose…</button>
            </div>
          </div>
          {@render history()}
        {:else}
          {#if kind === 'local'}
            <label>
              <span>Shell</span>
              <input bind:value={shell} placeholder="your login shell ($SHELL)" spellcheck="false" autocomplete="off" />
            </label>
            <label>
              <span>Arguments</span>
              <input bind:value={shellArgs} placeholder="-l" spellcheck="false" autocomplete="off" />
            </label>
          {:else}
            <label>
              <span>Command</span>
              <input bind:value={cmdLine} placeholder="kubectl exec -it web-0 -- bash" spellcheck="false" autocomplete="off" />
            </label>
          {/if}
          <label>
            <span>Start folder</span>
            <input bind:value={cwd} placeholder="~" spellcheck="false" autocomplete="off" />
          </label>
          <label class="top">
            <span>Environment</span>
            <textarea bind:value={envLines} rows="3" placeholder="NAME=value, one a line" spellcheck="false" autocomplete="off"></textarea>
          </label>
        {/if}
        {#if !host || host.id}
          <label class="folder">
            <span>Folder</span>
            <Combobox bind:value={folder} options={folders} none="None" placeholder="none" />
          </label>
        {/if}
        {#if !host && kind === 'ssh'}
          <div class="keep">
            <span>Keep it in</span>
            <Segmented label="Keep it in" options={KEEP} bind:value={keep} />
          </div>
        {/if}
        {#if !host || (own && kind !== 'ssh')}
          <div class="preview">
            <p class="hint">
              {#if kind === 'mosh'}
                Kept in Kairo only. Kairo runs (mosh starts its server over ssh, then talks UDP to the address ssh reached):
              {:else if kind === 'local' || kind === 'command'}
                Kept in Kairo only; runs on this computer, words as they are (no shell between), logged as any session:
              {:else if kind === 'ftp'}
                Kept in Kairo only; opens as files, its transfers logged. The password is asked when it connects, and kept in the keychain if you say so:
              {:else if kind === 'postgres'}
                Kept in Kairo only; opens as a query tab. The password goes to the keychain:
              {:else if kind === 'sqlite'}
                Kept in Kairo only; opens as a query tab. A file that is not there is never made:
              {:else if keep === 'config'}
                Added to <code>~/.ssh/config.d/skein.conf</code>, so <code>ssh {name.trim() || '<name>'}</code> works in any terminal too; the change is
                shown before it is written.
              {:else}
                Kept in Kairo only, written nowhere. Kairo runs:
              {/if}
            </p>
            <pre class="tk-mono">{preview}</pre>
          </div>
        {:else if own}
          <p class="hint">Kept in Kairo only. Its details have <b>Also Write to ~/.ssh/config…</b></p>
        {:else}
          <p class="hint">An empty field removes that line. Other lines of the block stay as they are. The folder is Kairo's: the ssh config is not changed for it.</p>
        {/if}
        {#if needsWriting && !hosts.writes}
          <p class="off">
            Writing ~/.ssh/config is off.
            <button type="button" class="tk-btn" onclick={turnOnWriting}>Turn On Writing</button>
          </p>
        {/if}
        {#if leftBehind}<p class="hint">{leftBehind}</p>{/if}
        {#if error}<p class="error">{error}</p>{/if}
        <div class="buttons tk-dialog-actions">
          <button type="button" class="tk-btn tk-dialog" onclick={cancel}>{made ? 'Close' : 'Cancel'}</button>
          <button type="submit" class="tk-btn tk-dialog tk-primary" disabled={busy || testing || (needsWriting && !hosts.writes)}>
            {needsWriting ? 'Review the Change' : host || made ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    {:else}
      <p>Kairo will write exactly this, back the files up in ~/.ssh/.skein-backups, and check the result with <code>ssh -G</code>. If the check fails, nothing is changed.</p>
      <pre class="diff">{#each plan.diff.split('\n') as l, i (i)}<span class:add={l.startsWith('+')} class:del={l.startsWith('-') && !l.startsWith('---')} class:file={l.startsWith('---')}>{l}
</span>{/each}</pre>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="buttons tk-dialog-actions">
        <button type="button" class="tk-btn tk-dialog" onclick={back}>Back</button>
        <button type="button" class="tk-btn tk-dialog tk-primary" disabled={busy} onclick={write}>Write</button>
      </div>
    {/if}
  </div>
</div>

<style>
  /* theme-kit draws the dialog (.tk-backdrop, .tk-dialog-box, .tk-btn.tk-dialog; STYLE.md,
     Dialogs and popovers); this one is wider, for the config text. */
  .modal.tk-dialog-box {
    width: min(620px, calc(100% - 32px));
  }
  h2 {
    margin: 0 0 12px;
    font-size: 14px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label,
  .keep {
    display: grid;
    grid-template-columns: 140px 1fr;
    align-items: center;
    gap: 8px;
    color: var(--text-tertiary);
  }
  .folder {
    --tk-field: var(--bg-sidebar);
    --tk-line: var(--border-subtle);
    --tk-fg: var(--text-primary);
  }
  .keep > :global(.tk-seg) {
    justify-self: start;
  }
  .kinds,
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
  }
  label.kind {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-primary);
  }
  .server {
    display: grid;
    grid-template-columns: 1fr 72px;
    gap: 8px;
  }
  .server input {
    min-width: 0;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .file input {
    flex: 1;
    min-width: 0;
  }
  .test {
    display: flex;
    align-items: baseline;
    gap: 10px;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
  .test .error {
    margin: 0;
  }
  .said {
    margin: -2px 0 0 148px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
  .said.error {
    color: var(--danger);
  }
  .warn {
    margin: -2px 0 0 148px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--danger);
  }
  label.top {
    align-items: start;
  }
  label.top > span {
    padding-top: 6px;
  }
  textarea {
    padding: 6px 8px;
    resize: vertical;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  input {
    height: 28px;
    padding: 0 8px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  input:disabled {
    opacity: 0.6;
  }
  .preview pre {
    margin: 4px 0 0;
    padding: 8px 10px;
    background: var(--bg-code);
    border: 1px solid var(--border-divider);
    border-radius: 6px;
    font-size: 12px;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .where,
  .hint {
    margin: 0;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .off {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-secondary);
    font-size: 12px;
  }
  .diff {
    max-height: 340px;
    overflow: auto;
    padding: 8px 10px;
    background: var(--bg-code);
    border: 1px solid var(--border-divider);
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 1.45;
  }
  .diff .add {
    color: var(--group-ok, #7fcf95);
  }
  .diff .del {
    color: var(--group-prod);
  }
  .diff .file {
    color: var(--text-tertiary);
    font-weight: 600;
  }
  .error {
    margin: 4px 0 0;
    color: var(--group-prod);
  }
</style>
