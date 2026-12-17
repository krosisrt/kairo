/** IPv4 addresses and ranges, IPv6 addresses. */

export function parseIPv4(s: string): number | null {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(s);
  if (!m) return null;
  const o = m.slice(1).map(Number);
  if (o.some((x, i) => x > 255 || (m[i + 1].length > 1 && m[i + 1].startsWith('0')))) return null;
  return ((o[0] << 24) >>> 0) + (o[1] << 16) + (o[2] << 8) + o[3];
}

export function formatIPv4(n: number): string {
  return [n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255].join('.');
}

/** What kind of address it is: private, loopback, documentation, public… */
export function scope4(n: number): string {
  const a = n >>> 24, b = (n >>> 16) & 255, c = (n >>> 8) & 255;
  if (a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168)) return 'private (RFC 1918)';
  if (a === 127) return 'loopback';
  if (a === 169 && b === 254) return 'link-local';
  if (a === 100 && b >= 64 && b <= 127) return 'shared (carrier-grade NAT)';
  if ((a === 192 && b === 0 && c === 2) || (a === 198 && b === 51 && c === 100) || (a === 203 && b === 0 && c === 113)) {
    return 'documentation (RFC 5737)';
  }
  if (a === 0) return '“this network”';
  if (a >= 224 && a <= 239) return 'multicast';
  if (a >= 240) return n === 0xffffffff ? 'broadcast' : 'reserved';
  return 'public';
}

export interface Range4 {
  addr: number;
  bits: number;
  mask: number;
  network: number;
  broadcast: number;
  first: number;
  last: number;
  hosts: number;
}

/** "10.0.0.0/22" (or a bare address, as a /32). */
export function parseCidr4(s: string): Range4 | null {
  const m = /^([\d.]+)(?:\/(\d{1,2}))?$/.exec(s);
  if (!m) return null;
  const addr = parseIPv4(m[1]);
  if (addr === null) return null;
  const bits = m[2] === undefined ? 32 : Number(m[2]);
  if (bits > 32) return null;
  const mask = bits === 0 ? 0 : (0xffffffff << (32 - bits)) >>> 0;
  const network = (addr & mask) >>> 0;
  const broadcast = (network | (~mask >>> 0)) >>> 0;
  const small = bits >= 31;
  return {
    addr, bits, mask, network, broadcast,
    first: small ? network : network + 1,
    last: small ? broadcast : broadcast - 1,
    hosts: small ? 2 ** (32 - bits) : 2 ** (32 - bits) - 2,
  };
}

/** Eight 16-bit groups, or null. Accepts "::", an embedded IPv4 tail and a %zone. */
export function parseIPv6(input: string): { groups: number[]; zone?: string; prefix?: number } | null {
  let s = input;
  let prefix: number | undefined;
  const slash = s.indexOf('/');
  if (slash >= 0) {
    const p = s.slice(slash + 1);
    if (!/^\d{1,3}$/.test(p) || Number(p) > 128) return null;
    prefix = Number(p);
    s = s.slice(0, slash);
  }
  let zone: string | undefined;
  const pct = s.indexOf('%');
  if (pct >= 0) {
    zone = s.slice(pct + 1);
    if (!/^[\w.-]+$/.test(zone)) return null;
    s = s.slice(0, pct);
  }
  if (!s.includes(':')) return null;
  let tail: number[] = [];
  const lastColon = s.lastIndexOf(':');
  const maybeV4 = s.slice(lastColon + 1);
  if (maybeV4.includes('.')) {
    const v4 = parseIPv4(maybeV4);
    if (v4 === null) return null;
    tail = [v4 >>> 16, v4 & 0xffff];
    // Keep a "::" just before the IPv4 part; drop a single separating ":".
    s = s.slice(0, lastColon + 1);
    if (!s.endsWith('::')) s = s.slice(0, -1);
  }
  const dbl = s.split('::');
  if (dbl.length > 2) return null;
  const part = (x: string) => (x === '' ? [] : x.split(':'));
  const head = part(dbl[0]);
  const rest = dbl.length === 2 ? part(dbl[1]) : [];
  const all = [...head, ...rest];
  if (all.some((g) => !/^[0-9a-f]{1,4}$/i.test(g))) return null;
  const need = 8 - tail.length;
  let groups: number[];
  if (dbl.length === 2) {
    const fill = need - head.length - rest.length;
    if (fill < 1) return null;
    groups = [...head.map((g) => parseInt(g, 16)), ...Array(fill).fill(0), ...rest.map((g) => parseInt(g, 16))];
  } else {
    if (head.length !== need) return null;
    groups = head.map((g) => parseInt(g, 16));
  }
  return { groups: [...groups, ...tail], zone, prefix };
}

/** RFC 5952: lowercase, the longest run of zero groups (2 or more) as "::". */
export function formatIPv6(groups: number[]): string {
  let best = -1, bestLen = 0;
  for (let i = 0; i < 8; ) {
    if (groups[i] !== 0) { i++; continue; }
    let j = i;
    while (j < 8 && groups[j] === 0) j++;
    if (j - i > bestLen && j - i >= 2) { best = i; bestLen = j - i; }
    i = j;
  }
  const hex = groups.map((g) => g.toString(16));
  if (best < 0) return hex.join(':');
  return `${hex.slice(0, best).join(':')}::${hex.slice(best + bestLen).join(':')}`;
}

export function expandIPv6(groups: number[]): string {
  return groups.map((g) => g.toString(16).padStart(4, '0')).join(':');
}

export function scope6(groups: number[]): string {
  const g0 = groups[0];
  if (groups.every((g, i) => (i < 7 ? g === 0 : g === 1))) return 'loopback';
  if (groups.every((g) => g === 0)) return 'unspecified';
  if ((g0 & 0xffc0) === 0xfe80) return 'link-local';
  if ((g0 & 0xfe00) === 0xfc00) return 'unique local (private)';
  if (g0 === 0x2001 && groups[1] === 0x0db8) return 'documentation (RFC 3849)';
  if ((g0 & 0xff00) === 0xff00) return 'multicast';
  if (groups.slice(0, 5).every((g) => g === 0) && groups[5] === 0xffff) return 'IPv4-mapped';
  return 'global';
}

/** Not part of a longer dotted number ("1.2.3.4.5" is a version, not an address). */
export const IPV4_PATTERN = /(?<!\d|\d\.)(?:\d{1,3}\.){3}\d{1,3}(?:\/\d{1,2})?(?!\.?\d)/g;
export const IPV6_PATTERN = /(?:[0-9a-fA-F]{1,4}:|:)(?::?[0-9a-fA-F]{0,4}){1,7}(?:%[\w.-]+)?(?:\/\d{1,3})?/g;
