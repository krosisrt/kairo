/** The import from the separate Skein app (skein/src-tauri/src/import.rs), and its words. */

export interface Part {
  added: number;
  same: number;
  left: string[];
}
export interface Found {
  hosts: number;
  macros: number;
  aliases: number;
  queries: number;
  tunnels: number;
  rules: number;
  themes: number;
  logs: number;
  log_bytes: number;
  secrets: { name: string; uses: string[] }[];
  problems: string[];
}
export interface Look {
  folder: string;
  open: boolean;
  taken: boolean;
  found: Found | null;
}

export type Kind = 'hosts' | 'macros' | 'queries' | 'tunnels' | 'rules' | 'themes' | 'logs';
export type Report = Partial<Record<Kind | 'settings' | 'aliases', Part | null>>;
export type TakenSecret = 'taken' | 'here' | 'none';

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

function size(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return bytes < 1024 ** 3 ? `${(bytes / 1024 ** 2).toFixed(1)} MB` : `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

export interface Row {
  kind: Kind;
  label: string;
  what: string;
  /** Ticked to begin with. */
  on: boolean;
}

/** What there is to take, a row a kind; none for a kind Skein has nothing of. */
export function rows(f: Found): Row[] {
  const macros = [f.macros && count(f.macros, 'macro'), f.aliases && count(f.aliases, 'alias', 'aliases')].filter(Boolean).join(', ');
  const all: [Kind, string, string, boolean?][] = [
    ['hosts', 'Hosts, with their folders, settings and pins', f.hosts ? count(f.hosts, 'host') : ''],
    ['macros', 'Macros and aliases', macros],
    ['queries', 'Saved queries', f.queries ? count(f.queries, 'query', 'queries') : ''],
    ['tunnels', 'Tunnels', f.tunnels ? count(f.tunnels, 'tunnel') : ''],
    ['rules', 'Highlight rules', f.rules ? count(f.rules, 'set') : ''],
    ['themes', 'Colour schemes and themes', f.themes ? count(f.themes, 'file') : ''],
    ['logs', 'Logs of past sessions', f.logs ? `${count(f.logs, 'file')}, ${size(f.log_bytes)}` : '', false],
  ];
  return all.filter(([, , what]) => what).map(([kind, label, what, on = true]) => ({ kind, label, what, on }));
}

const NAMES: [keyof Report, string][] = [
  ['hosts', 'Hosts'],
  ['settings', 'Settings of hosts and folders'],
  ['macros', 'Macros'],
  ['aliases', 'Aliases'],
  ['queries', 'Saved queries'],
  ['tunnels', 'Tunnels'],
  ['rules', 'Highlight rules'],
  ['themes', 'Colour schemes and themes'],
  ['logs', 'Logs'],
];

export interface Line {
  label: string;
  what: string;
  left: string[];
}

/** The report as lines; a kind with nothing to say has none. */
export function lines(r: Report): Line[] {
  return NAMES.flatMap(([kind, label]) => {
    const p = r[kind];
    if (!p || !(p.added || p.same || p.left.length)) return [];
    const what = [`${p.added} added`, p.same && `${p.same} here already`, p.left.length && `${p.left.length} left out`].filter(Boolean).join(', ');
    return [{ label, what, left: p.left }];
  });
}

/** What became of the passwords. A no to the system's question is no fault, and neither is a name
 *  with nothing behind it: such a login asks. */
export function secretLine(done: { name: string; got: TakenSecret | 'no' }[], asked: number): Line {
  const n = (got: string) => done.filter((d) => d.got === got).length;
  const what = [`${n('taken')} added`, n('here') && `${n('here')} here already`].filter(Boolean).join(', ');
  const left = done.filter((d) => d.got === 'no' || d.got === 'none').map((d) => `${d.name}: ${d.got === 'no' ? 'not given' : 'not in Skein’s keychain'}`);
  if (done.length < asked) left.push(`${count(asked - done.length, 'more', 'more')}, skipped`);
  return { label: 'Passwords', what: left.length ? `${what}. Kairo asks for the others at the next login` : what, left };
}
