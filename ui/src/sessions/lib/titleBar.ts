/**
 * What the title bar and the status bar say of the sessions (SKEIN-44): the pure parts, tested in
 * titleBar.test.ts: the words, the window's counts and their chips, and the ladder that trims the
 * status bar when it is narrow.
 */
import type { BarChip } from '@krosis/theme-kit';

// ----- Words -----

/** Where a prompt ends: `$ `, `# `, `% `, `> `, `❯ `, `➜ `, as most do (notices' DEFAULT_PROMPT). Not
 *  `~ `, which can be the folder before the prompt's end (`~ ❯ ls`): TILDE_PROMPT. */
const PROMPT_END = /[$#%>❯➜]\s/;
/** oh-my-zsh's default theme, two spaces after the arrow: `➜  src git:(main) ✗ `. */
const ARROW_PROMPT = /^(?:\(\S+\)\s+)?➜\s{2,}\S+\s+(?:git:\(\S*\)\s+(?:✗\s+)?)?/;
/** A prompt that is only the folder, at home: `~ `, `user@web1 ~ `. Not when the prompt's end is still
 *  to come (`~ ❯ ls`, `~ main ❯ ls`, `~ (main) > ls`); another `>` is the command's (`~ echo a > b`). */
const TILDE_PROMPT = /^(?:\(\S+\)\s+)?(?:\S+@\S+\s+)?~\s+(?!\s|(?:.*\s)?[$#%❯➜]\s|(?:\([^)]*\)\s+)?>\s)/;

/** The command without the prompt before it: the watch keeps the line as the screen showed it at
 *  Enter. `prompt` is the host's own (`prompt` in hosts.toml), matched up to its end. */
export function commandText(line: string, prompt: RegExp | null = null): string {
  const text = line.trim();
  if (prompt) {
    // The pattern is anchored at the line's end (the prompt alone); here the command follows it.
    const src = prompt.source.endsWith('$') && !prompt.source.endsWith('\\$') ? prompt.source.slice(0, -1) : prompt.source;
    let m: RegExpExecArray | null = null;
    try {
      m = new RegExp(src, prompt.flags.replace('g', '')).exec(text);
    } catch {
      m = null;
    }
    if (m && m[0] && m.index + m[0].length < text.length) return text.slice(m.index + m[0].length).trim();
  }
  const m = ARROW_PROMPT.exec(text) ?? TILDE_PROMPT.exec(text) ?? PROMPT_END.exec(text);
  return m ? text.slice(m.index + m[0].length).trim() : text;
}

/** user and host of an ssh target (`alias`, `user@host`, `user@host:port`, `[v6]:port`); the user
 *  the session logged in as when the target names none. */
export function whoOf(target: string, sessionUser = ''): { user: string; host: string } {
  const at = target.lastIndexOf('@');
  const user = at >= 0 ? target.slice(0, at) : sessionUser;
  let host = at >= 0 ? target.slice(at + 1) : target;
  const v6 = /^\[([^\]]+)\](?::\d+)?$/.exec(host);
  host = v6 ? v6[1] : host.replace(/:\d+$/, '');
  return { user, host };
}

/** The ssh command that opens the same session, for Copy. */
export function sshCommand(target: string): string {
  const port = /^(.*?)(?::(\d+))$/.exec(target);
  if (port && !port[1].endsWith(']') && port[1].includes(':')) return `ssh ${target}`; // a bare IPv6
  if (port) return `ssh -p ${port[2]} ${port[1].replace(/^(.*@)?\[(.*)\]$/, '$1$2')}`;
  return `ssh ${target}`;
}

/** The home folder as ~: /home/<user>, /Users/<user>, /root for root. */
export function tildePath(path: string, user: string): string {
  const homes = user ? [`/home/${user}`, `/Users/${user}`, ...(user === 'root' ? ['/root'] : [])] : [];
  for (const h of homes) {
    if (path === h) return '~';
    if (path.startsWith(h + '/')) return '~' + path.slice(h.length);
  }
  return path;
}

/** A folder three ways, from long to short: whole, its first and last names, its last name. */
export function pathForms(path: string): [string, string, string] {
  const abs = path.startsWith('/');
  const names = path.split('/').filter(Boolean);
  const last = names.length ? names[names.length - 1] : path || '/';
  if (names.length <= 2) return [path, path, last];
  const first = abs ? `/${names[0]}` : names[0];
  return [path, `${first}/…/${last}`, last];
}

/** How long, short and steady (the bar redraws it each second): 12s, 3m 12s, 12m, 1h 4m. */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 10) return `${m}m ${s % 60}s`;
  if (m < 60) return `${m}m`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

/** Black or white, whichever reads on `colour` (`#rgb` or `#rrggbb`); white for anything else. */
export function readableOn(colour: string | null): string {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(colour ?? '');
  if (!m) return '#ffffff';
  const hex = m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1];
  const lin = (i: number) => {
    const v = parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const l = 0.2126 * lin(0) + 0.7152 * lin(2) + 0.0722 * lin(4);
  // Contrast with black (l + 0.05) / 0.05 against white 1.05 / (l + 0.05): equal at l ≈ 0.179.
  return l > 0.179 ? '#000000' : '#ffffff';
}

/** What a click on the status bar opens: a menu for the session, or its command. */
export type BarMenu = 'host' | 'command';

// ----- The window's counts -----

export interface TabLike {
  key: number;
  state: string;
  notice?: unknown;
}

export interface TunnelLike {
  state: 'stopped' | 'starting' | 'running' | 'reconnecting' | 'failed';
}

export interface Counts<T extends TabLike, U extends TunnelLike> {
  /** Dropped or failed to connect: they want a reconnect. */
  down: T[];
  /** A notice not seen yet (SKEIN-27). */
  notices: T[];
  /** Tunnels someone wants up (stopped ones are the user's choice): how many, how many are up,
   *  and the ones that are not. */
  tunnels: { wanted: number; up: number; problems: U[] };
}

export function counts<T extends TabLike, U extends TunnelLike>(tabs: T[], tunnels: U[]): Counts<T, U> {
  const down = tabs.filter((t) => t.state === 'disconnected' || t.state === 'failed');
  const notices = tabs.filter((t) => !!t.notice);
  const wanted = tunnels.filter((t) => t.state !== 'stopped');
  const problems = wanted.filter((t) => t.state === 'reconnecting' || t.state === 'failed');
  return {
    down,
    notices,
    tunnels: { wanted: wanted.length, up: wanted.filter((t) => t.state === 'running').length, problems },
  };
}

/** The title bar's chips for them, beside the documents' ($lib/statusChips): a kind each, only while
 *  something needs you. */
export function sessionChips(c: Counts<TabLike & { title: string }, TunnelLike & { name: string }>): BarChip[] {
  const out: BarChip[] = [];
  const names = (ts: { title: string }[]) => ts.map((t) => t.title).join(', ');
  if (c.down.length) {
    const n = c.down.length;
    out.push({ kind: 'down', icon: 'down', tone: 'amber', full: `${n} disconnected`, short: String(n), count: n, title: `Disconnected: ${names(c.down)}` });
  }
  if (c.notices.length) {
    const n = c.notices.length;
    out.push({ kind: 'notices', icon: 'notices', tone: 'accent', full: `${n} ${n === 1 ? 'notice' : 'notices'}`, short: String(n), count: n, title: `Not seen yet: ${names(c.notices)}` });
  }
  const { up, wanted, problems } = c.tunnels;
  if (problems.length) {
    const which = problems.map((t) => `${t.name} ${t.state === 'failed' ? 'failed' : 'reconnecting'}`).join(', ');
    out.push({ kind: 'tunnels', icon: 'tunnels', tone: 'amber', full: `tunnels ${up}/${wanted}`, short: `${up}/${wanted}`, count: problems.length, title: `Tunnels: ${up} of ${wanted} up. ${which}` });
  }
  return out;
}

// ----- Trimming (owner, 2026-12-15: "condense, reduce, trim when needed") -----

/** A step back to something longer needs this to spare, so a clock that grows a digit or a pixel
 *  of rounding cannot make a bar flicker between two steps. */
export const SLACK = 12;

/** What the status bar shows of the session. The log's path takes what is left. */
export interface StatusLayout {
  path: 'full' | 'middle' | 'last';
  cmd: 'full' | 'time' | 'none';
  route: boolean;
}

/** First the log's path (it shrinks down to `log` below before any step), then the route, the
 *  folder's middle, the command's words, the folder down to its name, the command. */
export const STATUS_LADDER: readonly StatusLayout[] = [
  { path: 'full', cmd: 'full', route: true },
  { path: 'full', cmd: 'full', route: false },
  { path: 'middle', cmd: 'full', route: false },
  { path: 'middle', cmd: 'time', route: false },
  { path: 'last', cmd: 'time', route: false },
  { path: 'last', cmd: 'none', route: false },
];

export interface StatusWidths {
  /** `● connected`, or why the session ended. */
  state: number;
  path: { full: number; middle: number; last: number };
  cmd: { full: number; time: number };
  route: number;
  /** The least the log's path is worth showing at. */
  log: number;
  size: number;
  gap: number;
}

/** The width a step of the status bar needs. */
export function statusNeed(l: StatusLayout, w: StatusWidths): number {
  const parts = [w.state, w.path[l.path], l.cmd === 'none' ? 0 : w.cmd[l.cmd], l.route ? w.route : 0, w.log, w.size].filter((x) => x > 0);
  return parts.reduce((a, b) => a + b, 0) + Math.max(0, parts.length - 1) * w.gap;
}

/** The first step that fits, the last when none does; back to a longer one needs SLACK. */
export function pickStatus(w: StatusWidths, avail: number, current: number): number {
  const i = STATUS_LADDER.findIndex((l, i) => statusNeed(l, w) + (i < current ? SLACK : 0) <= avail);
  return i < 0 ? STATUS_LADDER.length - 1 : i;
}

/** How the session stands, in the status bar: the host is at the top left, so it is named only
 *  where the text says why the session ended. */
export function stateText(who: string, label: string, endText: string | null | undefined): string {
  return endText ? `${who}: ${endText}` : label;
}
