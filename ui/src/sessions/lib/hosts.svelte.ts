import { unclearPassword, withoutPassword } from './address';
import { invoke } from '@tauri-apps/api/core';

/** Who owns a host's ssh fields (DESIGN D10, SKEIN-40): its block in the ssh config, Skein
 *  writing it to config.d/skein.conf, or Skein only. */
export type Owner = 'config' | 'written' | 'skein';
/** Whether the store and the config agree on a host (docs/connections/PLAN.md, the sync). */
export type LinkState = 'in_step' | 'missing' | 'edited' | 'clash';

/** The ssh fields Skein keeps for a host (a copy for a config host). */
export interface SshFields {
  hostName?: string | null;
  user?: string | null;
  port?: number | null;
  identityFile?: string | null;
  proxyJump?: string | null;
}

/** What the review sheet asks (`skein::store::sync::ReviewItem`). */
export type ReviewItem =
  | { kind: 'missing'; id: string; name: string; owner: Owner; lastFile: string | null; renamedTo: { id: string; name: string } | null; ssh: SshFields }
  | { kind: 'edited'; id: string; name: string; file: string; line: number; inFile: SshFields; skein: SshFields }
  | { kind: 'clash'; id: string; name: string; file: string; line: number; inFile: SshFields; skein: SshFields };

/** A host, as `hosts_list` returns it: from ~/.ssh/config (DESIGN §4) or Skein's store (D10). */
export interface Host {
  alias: string;
  aliases: string[];
  file: string;
  line: number;
  group: string | null;
  notes: string[];
  options: [string, string][];
  hostName: string | null;
  user: string | null;
  port: string | null;
  proxyJump: string | null;
  tabColor: string | null;
  /** The host list's look (hosts.toml `icon`, `icon_color`, `text_color`). */
  icon: string | null;
  iconColor: string | null;
  textColor: string | null;
  /** The name shown, from the config's `#: title=` (DESIGN §4a); the alias otherwise. */
  title: string | null;
  /** The store's (null without a store): its id, owner, state and last use. */
  id?: string | null;
  owner?: Owner | null;
  state?: LinkState | null;
  /** A config host moved in Skein: not in the folder its heading says (SKEIN-62). */
  moved?: boolean;
  lastOpened?: string | null;
  /** `ssh` (none: a config host), or `mosh`, `local`, `command` (SKEIN-46). */
  kind?: Kind;
  /** A local shell's, a command's or a file host's own fields. */
  params?: LocalParams | CommandParams | FtpParams | PgParams | SqliteParams | null;
}

/** The kinds of connection (docs/connections/PLAN.md, "Connection kinds"; SKEIN-46, SKEIN-41). */
export type Kind = 'ssh' | 'mosh' | 'local' | 'command' | 'ftp' | 'postgres' | 'sqlite';

/** A PostgreSQL host (SKEIN-68), as the core's `db::postgres::PgParams`: it opens as a query tab. */
export interface PgParams {
  /** As the ssh host sees it when there is one; or, starting with `/`, its socket's folder. */
  host: string;
  /** 5432. */
  port?: number | null;
  /** The user's name when none, as psql. */
  database?: string | null;
  user: string;
  /** 'require' (encrypted, the certificate checked), 'prefer' (when offered, not checked), 'off'. */
  tls?: 'require' | 'prefer' | 'off' | null;
  /** The ssh host to go through; none: directly. */
  via?: string | null;
  /** Its query history is kept (yes when unset). */
  history?: boolean | null;
}

/** A PostgreSQL host as an address: `postgres://app@db.local:5433/shop`. */
export function pgUrl(p: PgParams): string {
  const port = p.port && p.port !== 5432 ? `:${p.port}` : '';
  const at = p.host.startsWith('/') ? `${p.host}${port}, ` : `${p.host || '<server>'}${port}/`;
  return `${p.host.startsWith('/') ? '' : 'postgres://'}${p.user || '<user>'}@${at}${p.database || p.user || '<database>'}`;
}

/** The encryption a connection starts with: ssh encrypts already. */
export const pgTls = (via: string | null | undefined): NonNullable<PgParams['tls']> => (via ? 'prefer' : 'require');

/** A SQLite file (SKEIN-68), as the core's `db::sqlite::SqliteParams`: it opens as a query tab. */
export interface SqliteParams {
  /** A whole path, or one from `~`. */
  file: string;
  /** Its query history is kept (yes when unset). */
  history?: boolean | null;
}

/** A database: it opens as a query tab. */
export const isDatabase = (kind: Kind | null | undefined) => kind === 'postgres' || kind === 'sqlite';

/** Where a database is: a server's address, a file. */
export const databaseText = (kind: Kind | null | undefined, p: NonNullable<Host['params']>) => (kind === 'sqlite' ? (p as SqliteParams).file : pgUrl(p as PgParams));

/** A kind with a terminal: not a file host's, nor a database's. */
export const hasTerminal = (kind: Kind | null | undefined) => kind !== 'ftp' && !isDatabase(kind);

/** An FTP or FTPS file host (SKEIN-41), as the core's `ftp::FtpParams`: it opens as files. */
export interface FtpParams {
  host: string;
  /** 21; 990 for implicit FTPS. */
  port?: number | null;
  user: string;
  /** 'explicit' (AUTH TLS), 'implicit' (TLS from the start, 990), 'none' (unencrypted). */
  tls: 'none' | 'explicit' | 'implicit';
  passive?: boolean;
  /** Where the files open; the login folder when none. */
  start?: string | null;
  /** File names' encoding: 'utf-8' (default) or 'latin1' for old servers. */
  encoding?: string | null;
}

/** An FTP host as an address: `ftps://backup@10.20.0.12:990/volume1`. */
export function ftpUrl(p: FtpParams): string {
  const scheme = p.tls === 'none' ? 'ftp' : 'ftps';
  const port = p.port && p.port !== (p.tls === 'implicit' ? 990 : 21) ? `:${p.port}` : '';
  const start = p.start ? (p.start.startsWith('/') ? p.start : `/${p.start}`) : '';
  return `${scheme}://${p.user ? `${p.user}@` : ''}${p.host || '<address>'}${port}${start}`;
}

/** A local shell profile: a shell, its arguments, where it starts, its environment. */
export interface LocalParams {
  shell?: string | null;
  args?: string[] | null;
  cwd?: string | null;
  env?: Record<string, string>;
}

/** A command: any program in a terminal, its words as they are, no shell between. */
export interface CommandParams {
  program: string;
  args?: string[];
  cwd?: string | null;
  env?: Record<string, string>;
}

/** A local shell or a command: it runs on this computer, in a local tab. */
export const runsHere = (kind: Kind | null | undefined) => kind === 'local' || kind === 'command';

/** The tab a host opens as, however it is opened: a file host its files, a database its tables, a
 *  local shell or a command here. */
export function opensAs(h: Pick<Host, 'alias' | 'title' | 'kind'>): { kind: 'files' | 'database' | 'local' | 'ssh'; title: string } {
  const title = h.title ?? h.alias;
  if (h.kind === 'ftp') return { kind: 'files', title: `${title} · Files` };
  if (isDatabase(h.kind)) return { kind: 'database', title };
  if (runsHere(h.kind)) return { kind: 'local', title };
  return { kind: 'ssh', title: h.alias };
}

/** Connect with Debug is ssh's own -v: mosh has none, and the rest is no ssh. */
export const canDebug = (kind: Kind | null | undefined) => !kind || kind === 'ssh';

/** The list's tag for a kind that is not ssh (PLAN.md: SHELL, CMD, MOSH, FTP or FTPS); none for
 *  ssh. A file host's tag says whether it is encrypted. */
export function kindTag(kind: Kind | null | undefined, params?: Host['params']): string {
  if (kind === 'ftp') return (params as FtpParams | null | undefined)?.tls === 'none' ? 'FTP' : 'FTPS';
  if (kind === 'postgres') return 'PG';
  if (kind === 'sqlite') return 'SQLITE';
  return kind === 'local' ? 'SHELL' : kind === 'command' ? 'CMD' : kind === 'mosh' ? 'MOSH' : '';
}

/** A kind's icon when the host has none of its own (Lucide names). */
export function kindIcon(kind: Kind | null | undefined): string | null {
  return kind === 'local' ? 'square-terminal' : kind === 'command' ? 'square-chevron-right' : kind === 'mosh' ? 'radio-tower' : kind === 'ftp' ? 'hard-drive' : isDatabase(kind) ? 'database' : null;
}

/**
 * A command line as words (SKEIN-46: a command's program and arguments, passed as they are, no
 * shell between). Spaces separate words; single or double quotes keep spaces in one; a
 * backslash takes the next character as it is.
 */
export function splitWords(line: string): string[] {
  const words: string[] = [];
  let cur = '';
  let has = false;
  let quote: string | null = null;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quote) {
      if (c === quote) quote = null;
      else if (c === '\\' && quote === '"' && i + 1 < line.length) cur += line[++i];
      else cur += c;
    } else if (c === '"' || c === "'") {
      quote = c;
      has = true;
    } else if (c === '\\' && i + 1 < line.length) {
      cur += line[++i];
      has = true;
    } else if (/\s/.test(c)) {
      if (has || cur) words.push(cur);
      cur = '';
      has = false;
    } else {
      cur += c;
    }
  }
  if (has || cur) words.push(cur);
  return words;
}

/** Words back as one line [`splitWords`] reads the same: quoted when needed. */
export function joinWords(words: readonly string[]): string {
  return words.map((w) => (w && /^[\w@%+=:,./~-]+$/.test(w) ? w : `'${w.replace(/'/g, `'"'"'`)}'`)).join(' ');
}

/** `KEY=value` lines (blank lines and # comments skipped) as an environment; a bad line throws. */
export function parseEnv(text: string): Record<string, string> {
  const env: Record<string, string> = {};
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    if (!line || line.startsWith('#')) continue;
    const at = line.indexOf('=');
    const key = at > 0 ? line.slice(0, at).trim() : '';
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) throw new Error(`"${line}" is not NAME=value`);
    env[key] = line.slice(at + 1);
  }
  return env;
}

export const envText = (env: Record<string, string> | null | undefined) =>
  Object.entries(env ?? {})
    .map(([k, v]) => `${k}=${v}`)
    .join('\n');

/** What a local shell profile or a command runs, in one line (the list's subtitle). */
export function runsText(kind: Kind | null | undefined, p: Host['params']): string {
  // Only a local shell or a command runs here; a file host or a database has nothing to run.
  if (!p || !hasTerminal(kind)) return '';
  if (kind === 'command') {
    const c = p as CommandParams;
    return joinWords([c.program, ...(c.args ?? [])]);
  }
  const l = p as LocalParams;
  // No shell set: the login shell, named as the user knows it (not quoted).
  return [l.shell ? joinWords([l.shell]) : '$SHELL', joinWords(l.args ?? ['-l']), l.cwd ? `in ${l.cwd}` : ''].filter(Boolean).join(' ');
}

/** A folder's look and settings: hosts.toml's over its heading's `#: group` line (DESIGN §4a, §5). */
export interface GroupMeta {
  name: string;
  icon: string | null;
  color: string | null;
  collapsed: boolean;
  /** What the ssh config says: a reset goes back to it. */
  configIcon: string | null;
  configColor: string | null;
  /** The `[group]` table of hosts.toml its settings are written to. */
  group: string;
  tint: number | null;
  warn: boolean;
}

export interface HostList {
  hosts: Host[];
  patterns: { patterns: string[]; file: string; line: number }[];
  matches: { criteria: string; file: string; line: number }[];
  files: string[];
  warnings: string[];
  groupMeta: GroupMeta[];
  /** Every folder, in order: the config's headings, then those made in Skein; empty ones too. */
  folders?: string[];
  /** The Pinned section's aliases, in order (theme-kit TK11). */
  pinned: string[];
  /** What the sync asks (SKEIN-40). */
  review?: ReviewItem[];
  /** The store could not be opened: the list is the config's alone. */
  storeError?: string | null;
}

/** A recent target (Quick connect, SKEIN-40). */
export interface Recent {
  target: string;
  openedAt: string;
  times: number;
}

/** A host gone from the config, still kept (dimmed until the user chooses). */
export const isMissing = (h: Pick<Host, 'state'>) => h.state === 'missing';

/** Something about the host waits for the user (the review sheet). */
export const needsReview = (h: Pick<Host, 'state'>) => !!h.state && h.state !== 'in_step';

/** Where a host's ssh fields live, in words. */
export function ownerText(owner: Owner | null | undefined): string {
  if (owner === 'written') return 'Kairo, written to ~/.ssh/config.d/skein.conf';
  if (owner === 'skein') return 'Kairo only (not in ~/.ssh/config)';
  return '~/.ssh/config';
}

/** Why a row is marked, for its tooltip. */
export function stateText(h: Pick<Host, 'state' | 'alias'>): string {
  switch (h.state) {
    case 'missing':
      return `${h.alias} is no longer in ~/.ssh/config: kept until you choose (review)`;
    case 'edited':
      return `${h.alias}'s block in config.d/skein.conf was changed outside Kairo (review)`;
    case 'clash':
      return `A block in ~/.ssh/config has the name of Kairo's ${h.alias} (review)`;
    default:
      return '';
  }
}

/** The block a host's fields make, as Skein writes it (the New connection dialog's preview). */
export function blockLines(name: string, f: SshFields): string[] {
  const t = (v: string | number | null | undefined) => (v === null || v === undefined ? '' : String(v).trim());
  const port = t(f.port);
  return [
    `Host ${name.trim()}`,
    t(f.hostName) && `  HostName ${t(f.hostName)}`,
    t(f.user) && `  User ${t(f.user)}`,
    port && port !== '22' && `  Port ${port}`,
    t(f.identityFile) && `  IdentityFile ${t(f.identityFile)}`,
    t(f.proxyJump) && `  ProxyJump ${t(f.proxyJump)}`,
  ].filter((l): l is string => !!l);
}

/** The command line Skein runs for a Skein-only host (`skein::connect`). */
export function commandLine(name: string, f: SshFields): string {
  const t = (v: string | number | null | undefined) => (v === null || v === undefined ? '' : String(v).trim());
  const port = t(f.port);
  const opts = [
    t(f.hostName) && `HostName=${t(f.hostName)}`,
    t(f.user) && `User=${t(f.user)}`,
    port && port !== '22' && `Port=${port}`,
    t(f.identityFile) && `IdentityFile=${t(f.identityFile)}`,
    t(f.proxyJump) && `ProxyJump=${t(f.proxyJump)}`,
  ].filter((o): o is string => !!o);
  return ['ssh', ...opts.map((o) => `-o ${o}`), name.trim() || '<name>'].join(' ');
}

/** "3 hours ago", "yesterday", "12 Dec": when a host was last opened. */
export function agoText(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return '';
  const then = new Date(iso);
  if (Number.isNaN(then.getTime())) return '';
  const mins = Math.round((now.getTime() - then.getTime()) / 60000);
  if (mins < 1) return 'just now';
  if (mins < 60) return `${mins} min ago`;
  const hours = Math.round(mins / 60);
  if (hours < 24) return `${hours} ${hours === 1 ? 'hour' : 'hours'} ago`;
  const days = Math.round(hours / 24);
  if (days === 1) return 'yesterday';
  if (days < 7) return `${days} days ago`;
  return then.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
}

export interface HostGroup {
  name: string;
  hosts: Host[];
}

/** `names` with `name` put before the one now at `index` (none: last), whether it was in it or not. */
export function reordered(names: readonly string[], name: string, index?: number): string[] {
  const rest = names.filter((n) => n !== name);
  const from = names.indexOf(name);
  let at = index ?? rest.length;
  if (from >= 0 && index !== undefined && from < index) at--;
  rest.splice(Math.max(0, Math.min(at, rest.length)), 0, name);
  return rest;
}

/** A name like `name` that is not in `taken`: `web-1` gives `web-2`, `nas` gives `nas-2`. */
export function freeName(name: string, taken: Iterable<string>): string {
  const all = new Set(taken);
  if (!all.has(name)) return name;
  const [, stem, n] = /^(.*?)(?:-(\d{1,6}))?$/s.exec(name)!;
  for (let i = n ? Number(n) + 1 : 2; ; i++) if (!all.has(`${stem}-${i}`)) return `${stem}-${i}`;
}

/** The list's name for the hosts in no folder. */
export const NO_FOLDER = 'Hosts';

/** Hosts in groups; hosts with no group first, under "Hosts", wherever they are saved (SKEIN-60:
 *  a group never says where a host is kept; its details do). `folders`: every folder, in the
 *  order to list them, empty ones too, so a moved host never moves a folder (SKEIN-62). */
export function groupHosts(hosts: Host[], folders: readonly string[] = []): HostGroup[] {
  const groups: HostGroup[] = folders.map((name) => ({ name, hosts: [] }));
  for (const h of hosts) {
    const name = h.group ?? NO_FOLDER;
    let g = groups.find((x) => x.name === name);
    if (!g) {
      g = { name, hosts: [] };
      if (h.group === null) groups.unshift(g);
      else groups.push(g);
    }
    g.hosts.push(h);
  }
  return groups;
}

/** The way to a host (SKEIN-26): its jump hosts, you first, from `ssh -G` (nested). */
export interface Route {
  hops: { label: string; target: string }[];
  proxyCommand: boolean;
}

/** "via bastion-0, bastion-1", or "via a proxy command"; empty for a direct host. */
export function viaText(route: Route | undefined, ownJump: string | null = null): string {
  if (route?.hops.length) return `via ${route.hops.map((h) => h.label).join(', ')}`;
  if (route?.proxyCommand) return 'via a proxy command';
  return ownJump ? `via ${ownJump}` : '';
}

/** The status bar's "you → bastion-1 → prod-db-1"; empty for a direct host. */
export function routeLine(route: readonly string[], host: string): string {
  return route.length ? ['you', ...route, host].join(' → ') : '';
}

class HostStore {
  list = $state<HostList>({ hosts: [], patterns: [], matches: [], files: [], warnings: [], groupMeta: [], pinned: [], review: [] });
  /** The last targets opened (Quick connect, SKEIN-40), loaded when the palette opens. */
  recents = $state<Recent[]>([]);

  async loadRecents() {
    try {
      this.recents = (await invoke<Recent[]>('conn_recents', { limit: 8 })).filter((r) => !unclearPassword(r.target)).map((r) => ({ ...r, target: withoutPassword(r.target) }));
    } catch {
      /* outside Tauri, or no store */
    }
  }
  loaded = $state(false);
  /** skein may add and edit hosts in ~/.ssh/config (Settings › Connections). */
  writes = $state(false);
  /** The routes of hosts that go through a jump host or a proxy command, by alias (SKEIN-26:
   *  `ssh -G` in the background; empty when the config has `Match exec`). */
  routes = $state<Record<string, Route>>({});

  async loadRoutes() {
    try {
      this.routes = await invoke<Record<string, Route>>('host_routes');
    } catch {
      /* outside Tauri */
    }
  }

  async load() {
    try {
      this.list = await invoke<HostList>('hosts_list');
      this.writes = (await invoke<{ enabled: boolean }>('ssh_write_status')).enabled;
    } catch (err) {
      console.error('hosts_list failed:', err);
    }
    this.loaded = true;
  }

  /** Re-reads when the ssh config or skein's settings change. */
  async watch() {
    try {
      const { listen } = await import('@tauri-apps/api/event');
      await listen('hosts-changed', () => void this.load());
      await listen('host-routes', () => void this.loadRoutes());
      void this.loadRoutes();
    } catch {
      /* outside Tauri */
    }
  }

  find(alias: string): Host | undefined {
    return this.list.hosts.find((h) => h.alias === alias || h.aliases.includes(alias));
  }

  /** A folder's look and settings, or undefined when it has none; a group's name has no case. */
  folder(name: string | null | undefined): GroupMeta | undefined {
    const n = name?.toLowerCase();
    return n === undefined ? undefined : this.list.groupMeta.find((g) => g.name.toLowerCase() === n);
  }

  /** Every folder's name, in the list's order: the choices of a folder field or menu. */
  folderNames(): string[] {
    return groupHosts(this.list.hosts, this.list.folders)
      .map((g) => g.name)
      .filter((n) => n !== NO_FOLDER);
  }

  /** Lists a host in a folder (null: under "Hosts"): shown at once, then kept in Skein's store;
   *  `~/.ssh/config` is never written (SKEIN-62). */
  async move(h: Host, folder: string | null) {
    if (!h.id) throw new Error('Kairo has no store to keep it in');
    const shown = this.list.hosts.find((x) => x.id === h.id);
    if (shown) shown.group = folder;
    try {
      await invoke('conn_move', { id: h.id, folder });
    } catch (e) {
      void this.load();
      throw e;
    }
  }

  /** Puts the folder `name` before the one at `index` of `folderNames()` (its length: last): shown at
   *  once, then kept in Kairo's store (OCU-102). */
  async moveFolder(name: string, index: number) {
    const now = this.folderNames();
    const names = reordered(now, name, index);
    if (names.join('\n') === now.join('\n')) return;
    this.list.folders = names;
    try {
      await invoke('folder_order', { names });
    } catch (e) {
      void this.load();
      throw e;
    }
  }

  isPinned(alias: string): boolean {
    return this.list.pinned.includes(alias);
  }

  /** The Pinned section (theme-kit TK11): shown at once, then kept in hosts.toml; the other
   *  windows follow on `hosts-changed`. */
  async setPinned(aliases: string[]) {
    this.list.pinned = aliases;
    try {
      await invoke('pinned_set', { aliases });
    } catch (err) {
      console.error('pinned_set failed:', err);
      void this.load();
    }
  }

  /** Pins `alias` at `index` (the end by default), moving it there if already pinned. */
  pin(alias: string, index?: number) {
    void this.setPinned(reordered(this.list.pinned, alias, index));
  }

  unpin(alias: string) {
    void this.setPinned(this.list.pinned.filter((a) => a !== alias));
  }
}

export const hosts = new HostStore();

/** How a Files tab reaches its host (SKEIN-41): ftp or ftps for a file host or a typed ftp:// or
 *  ftps://, sftp for the others. */
export function filesVia(target: string | null): 'ftp' | 'ftps' | 'sftp' {
  const typed = /^(ftps?):\/\//i.exec(target ?? '');
  if (typed) return typed[1].toLowerCase() as 'ftp' | 'ftps';
  const h = target ? hosts.find(target) : undefined;
  if (h?.kind === 'ftp') return (h.params as FtpParams | null)?.tls === 'none' ? 'ftp' : 'ftps';
  return 'sftp';
}
