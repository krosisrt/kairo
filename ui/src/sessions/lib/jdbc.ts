/**
 * A PostgreSQL link pasted into a host's form (OCU-103): JDBC's `jdbc:postgresql://host:port/database?…`,
 * and `postgres://…`, which psql and most hosting pages give. What cannot be used is named, by its name
 * only: a link may hold a password, so nothing here repeats what it says.
 */
import type { PgParams } from './hosts.svelte';

export interface PgLink {
  host: string | null;
  port: number | null;
  database: string | null;
  user: string | null;
  password: string | null;
  /** None: the link does not say. */
  tls: NonNullable<PgParams['tls']> | null;
  /** Names of settings in it that Kairo has no use for, and other servers. */
  unused: string[];
}

const TLS = new Map<string, NonNullable<PgParams['tls']>>([
  ['disable', 'off'],
  ['allow', 'prefer'],
  ['prefer', 'prefer'],
  ['require', 'require'],
  ['verify-ca', 'require'],
  ['verify-full', 'require'],
]);

/** Whether a text has such a link in it, in quotes or after a name too: it may hold a password. */
export const isLink = (text: string) => /(jdbc:|postgres(ql)?:\/\/)/i.test(text);

function decode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    // A password with a bare % in it, not written as links ask.
    return s;
  }
}

function portOf(text: string): number | null {
  if (!text) return null;
  if (!/^\d{1,5}$/.test(text) || Number(text) < 1 || Number(text) > 65535) throw new Error('The port in the link is not a number up to 65535.');
  return Number(text);
}

/** What a link says; an error says what is wrong with it. */
export function readLink(text: string): PgLink {
  const link = text.trim();
  const other = /^jdbc:([a-z0-9]+)/i.exec(link)?.[1].toLowerCase();
  if (other && other !== 'postgresql') throw new Error('This link is for another kind of database. Kairo reads links that start with jdbc:postgresql: or postgres://.');
  const scheme = /^(jdbc:postgresql:|postgres(?:ql)?:(?=\/\/))/i.exec(link);
  if (!scheme) throw new Error('A link starts with jdbc:postgresql: or postgres://.');
  const jdbc = !!other;
  const rest = link.slice(scheme[0].length);
  const q = rest.indexOf('?');
  const [place, query] = q < 0 ? [rest, ''] : [rest.slice(0, q), rest.slice(q + 1)];

  const out: PgLink = { host: null, port: null, database: null, user: null, password: null, tls: null, unused: [] };
  /** What comes after the server, as written. */
  let path = place;
  if (place.startsWith('//')) {
    const slash = place.indexOf('/', 2);
    path = slash < 0 ? '' : place.slice(slash + 1);
    let authority = slash < 0 ? place.slice(2) : place.slice(2, slash);
    out.database = decode(path) || null;
    const at = authority.lastIndexOf('@');
    if (at >= 0) {
      const login = authority.slice(0, at);
      const colon = login.indexOf(':');
      out.user = decode(colon < 0 ? login : login.slice(0, colon)) || null;
      if (colon >= 0) out.password = decode(login.slice(colon + 1)) || null;
      authority = authority.slice(at + 1);
    }
    const [first, ...others] = authority.split(',');
    if (others.length) out.unused.push(others.length === 1 ? 'its second server' : `its ${others.length} other servers`);
    const m = /^(\[[^\]]*\]|[^:]*)(?::(.*))?$/s.exec(first);
    if (!m || /\s/.test(first)) throw new Error('The server in the link cannot be read.');
    out.host = decode(m[1].replace(/^\[|\]$/g, '')) || null;
    out.port = portOf(m[2] ?? '');
  } else {
    // jdbc:postgresql:database, on this computer.
    out.database = decode(place.replace(/^\//, '')) || null;
  }
  // A bare / or ? in the password cuts the link short: its first half would pass for the server, and the
  // rest for the database. With an @ before it there is a user too.
  if (path.includes('@') || /(^|&)[^=&]*@/.test(query))
    throw new Error('The password in the link has a / or a ? in it, so it cannot be told where it ends. Write them as %2F and %3F, or leave the password out.');
  if (/(password|pwd)=/i.test(path + (out.host ?? ''))) throw new Error('The settings in the link come after a ?, which is missing.');
  // Without a server JDBC means this computer.
  if (jdbc) out.host ??= 'localhost';

  let ssl: boolean | null = null;
  for (const part of query.split('&').filter(Boolean)) {
    const eq = part.indexOf('=');
    const key = decode(eq < 0 ? part : part.slice(0, eq));
    const value = eq < 0 ? '' : decode(part.slice(eq + 1));
    const k = key.toLowerCase();
    if (k === 'user') out.user = value || out.user;
    else if (k === 'password') out.password = value || out.password;
    else if (k === 'sslmode' && TLS.has(value.toLowerCase())) out.tls = TLS.get(value.toLowerCase())!;
    else if (k === 'ssl') ssl = !/^(false|0|off)$/i.test(value);
    else if (!jdbc && k === 'host') out.host = value || out.host;
    else if (!jdbc && k === 'port') out.port = portOf(value);
    else if (!jdbc && k === 'dbname') out.database = value || out.database;
    else if (eq > 0 && /^[a-z][a-z0-9_.-]{0,40}$/i.test(key)) out.unused.push(key);
  }
  // `ssl=true` alone checks the certificate, as Required does; `ssl=false` alone says nothing in JDBC.
  if (!out.tls && ssl) out.tls = 'require';
  return out;
}
