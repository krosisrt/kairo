/** Numbers in other bases, as byte sizes and durations; HTTP statuses and Unix modes. */

export interface NumberToken {
  /** The integer value, when it is one. */
  int: bigint | null;
  /** The value as a float (may lose precision for huge integers). */
  value: number;
  base: 2 | 8 | 10 | 16;
  unit: string | null;
  kind: 'plain' | 'duration' | 'size';
}

const DURATION_MS: Record<string, number> = {
  ns: 1e-6, 'µs': 1e-3, us: 1e-3, ms: 1, s: 1000, sec: 1000, secs: 1000, m: 60_000, min: 60_000, mins: 60_000,
  h: 3_600_000, hr: 3_600_000, hrs: 3_600_000, d: 86_400_000,
};
const SIZE_BYTES: Record<string, number> = {
  b: 1, kb: 1e3, mb: 1e6, gb: 1e9, tb: 1e12, kib: 1024, mib: 1024 ** 2, gib: 1024 ** 3, tib: 1024 ** 4,
};

export function parseNumber(token: string): NumberToken | null {
  const t = token.trim().replace(/_/g, '');
  let m = /^(0x[0-9a-f]+|0b[01]+|0o[0-7]+)$/i.exec(t);
  if (m) {
    const int = BigInt(m[1].toLowerCase());
    const p = m[1][1].toLowerCase();
    return { int, value: Number(int), base: p === 'x' ? 16 : p === 'b' ? 2 : 8, unit: null, kind: 'plain' };
  }
  m = /^(-?\d+(?:\.\d+)?)\s?([a-zµ]+)?$/i.exec(t);
  if (!m) return null;
  const num = m[1];
  const unitRaw = m[2] ?? null;
  const int = /^-?\d+$/.test(num) ? BigInt(num) : null;
  const value = Number(num);
  if (!unitRaw) return { int, value, base: 10, unit: null, kind: 'plain' };
  if (DURATION_MS[unitRaw] !== undefined) return { int, value, base: 10, unit: unitRaw, kind: 'duration' };
  if (SIZE_BYTES[unitRaw.toLowerCase()] !== undefined) {
    return { int, value, base: 10, unit: unitRaw, kind: 'size' };
  }
  return null;
}

export function durationMs(n: NumberToken): number {
  return n.value * (DURATION_MS[n.unit ?? 'ms'] ?? 1);
}

export function sizeBytes(n: NumberToken): number {
  return n.value * (SIZE_BYTES[(n.unit ?? 'b').toLowerCase()] ?? 1);
}

/** "1 482 211" grouping with thin separators is hard to copy: use commas. */
export function grouped(n: bigint | number): string {
  const s = typeof n === 'bigint' ? n.toString() : String(n);
  const [i, f] = s.split('.');
  return i.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (f ? `.${f}` : '');
}

export function binaryGrouped(n: bigint): string {
  const s = (n < 0n ? -n : n).toString(2);
  const padded = s.padStart(Math.ceil(s.length / 4) * 4, '0');
  return (n < 0n ? '-' : '') + padded.replace(/(.{4})(?=.)/g, '$1 ');
}

/** "rwxr-xr-x" for 755; with setuid/setgid/sticky for a fourth digit. */
export function unixMode(octal: string): string | null {
  if (!/^0?[0-7]{3,4}$/.test(octal)) return null;
  const digits = octal.length === 5 || (octal.length === 4 && octal[0] !== '0') ? octal.slice(-4) : octal.slice(-3);
  const special = digits.length === 4 ? Number(digits[0]) : 0;
  const perms = digits.slice(-3).split('').map(Number);
  const tri = (v: number, x: string, on: boolean, S: string) => {
    const r = v & 4 ? 'r' : '-';
    const w = v & 2 ? 'w' : '-';
    const e = v & 1 ? (on ? x : 'x') : (on ? S : '-');
    return r + w + e;
  };
  return tri(perms[0], 's', !!(special & 4), 'S') + tri(perms[1], 's', !!(special & 2), 'S') + tri(perms[2], 't', !!(special & 1), 'T');
}

export const HTTP_STATUS: Record<number, string> = {
  100: 'Continue', 101: 'Switching Protocols', 103: 'Early Hints',
  200: 'OK', 201: 'Created', 202: 'Accepted', 203: 'Non-Authoritative Information', 204: 'No Content',
  205: 'Reset Content', 206: 'Partial Content', 207: 'Multi-Status',
  300: 'Multiple Choices', 301: 'Moved Permanently', 302: 'Found', 303: 'See Other', 304: 'Not Modified',
  307: 'Temporary Redirect', 308: 'Permanent Redirect',
  400: 'Bad Request', 401: 'Unauthorized', 402: 'Payment Required', 403: 'Forbidden', 404: 'Not Found',
  405: 'Method Not Allowed', 406: 'Not Acceptable', 407: 'Proxy Authentication Required', 408: 'Request Timeout',
  409: 'Conflict', 410: 'Gone', 411: 'Length Required', 412: 'Precondition Failed', 413: 'Content Too Large',
  414: 'URI Too Long', 415: 'Unsupported Media Type', 416: 'Range Not Satisfiable', 417: 'Expectation Failed',
  418: 'I’m a Teapot', 421: 'Misdirected Request', 422: 'Unprocessable Content', 423: 'Locked',
  424: 'Failed Dependency', 425: 'Too Early', 426: 'Upgrade Required', 428: 'Precondition Required',
  429: 'Too Many Requests', 431: 'Request Header Fields Too Large', 451: 'Unavailable For Legal Reasons',
  499: 'Client Closed Request (nginx)',
  500: 'Internal Server Error', 501: 'Not Implemented', 502: 'Bad Gateway', 503: 'Service Unavailable',
  504: 'Gateway Timeout', 505: 'HTTP Version Not Supported', 507: 'Insufficient Storage', 508: 'Loop Detected',
  511: 'Network Authentication Required',
};

export const NUMBER_PATTERN =
  /\b(?:0x[0-9a-fA-F]+|0b[01]+|0o[0-7]+|\d+(?:\.\d+)?(?:\s?(?:ns|µs|us|ms|secs?|mins?|hrs?|KiB|MiB|GiB|TiB|KB|MB|GB|TB|kB|[smhdB])\b)?)/g;
