/** Timestamps: Unix time in any unit, ISO 8601, RFC 2822, web-server log dates. */

export type EpochUnit = 's' | 'ms' | 'µs' | 'ns';

export const UNIT_NAMES: Record<EpochUnit, string> = {
  s: 'seconds', ms: 'milliseconds', 'µs': 'microseconds', ns: 'nanoseconds',
};

/** Plausible dates only: a bare number outside these years is not called a time. */
const MIN_YEAR = 1990;
const MAX_YEAR = 2100;

export function plausible(ms: number): boolean {
  if (!Number.isFinite(ms)) return false;
  const y = new Date(ms).getUTCFullYear();
  return y >= MIN_YEAR && y <= MAX_YEAR;
}

export interface Epoch {
  ms: number;
  unit: EpochUnit;
  /** Digits below a millisecond, kept so a round trip loses nothing ("456" of µs). */
  sub: string;
}

/**
 * A Unix timestamp: 9–10 digits are seconds, 11–13 milliseconds, 14–16
 * microseconds, 17–19 nanoseconds. Seconds may carry a fraction
 * ("1794566527.123"). Null when it isn't one, or lands outside 1990–2100.
 */
export function parseEpoch(token: string): Epoch | null {
  const m = /^(\d{9,19})(?:\.(\d{1,9}))?$/.exec(token.trim());
  if (!m) return null;
  const digits = m[1];
  const frac = m[2] ?? '';
  const n = digits.length;
  let ms: number;
  let unit: EpochUnit;
  let sub = '';
  if (n <= 10) {
    unit = 's';
    ms = Number(digits) * 1000 + (frac ? Number(frac.padEnd(3, '0').slice(0, 3)) : 0);
    sub = frac.length > 3 ? frac.slice(3) : '';
  } else if (frac) {
    return null;
  } else if (n <= 13) {
    unit = 'ms';
    ms = Number(digits);
  } else if (n <= 16) {
    unit = 'µs';
    ms = Number(digits.slice(0, n - 3));
    sub = digits.slice(n - 3);
  } else {
    unit = 'ns';
    ms = Number(digits.slice(0, n - 6));
    sub = digits.slice(n - 6);
  }
  return plausible(ms) ? { ms, unit, sub } : null;
}

/** Back to an epoch number in the given unit. */
export function formatEpoch(ms: number, unit: EpochUnit, sub = ''): string {
  if (unit === 's') {
    const s = Math.floor(ms / 1000);
    const rest = ms - s * 1000;
    return rest || sub ? `${s}.${String(rest).padStart(3, '0')}${sub}` : String(s);
  }
  if (unit === 'ms') return String(ms);
  if (unit === 'µs') return `${ms}${(sub || '').padEnd(3, '0').slice(0, 3)}`;
  return `${ms}${(sub || '').padEnd(6, '0').slice(0, 6)}`;
}

interface Parts { y: number; mo: number; d: number; h: number; mi: number; s: number }

const partsCache = new Map<string, Intl.DateTimeFormat>();
function partsIn(ms: number, tz: string): Parts {
  let f = partsCache.get(tz);
  if (!f) {
    f = new Intl.DateTimeFormat('en-US', {
      timeZone: tz, hourCycle: 'h23', year: 'numeric', month: '2-digit', day: '2-digit',
      hour: '2-digit', minute: '2-digit', second: '2-digit',
    });
    partsCache.set(tz, f);
  }
  const p: Record<string, number> = {};
  for (const x of f.formatToParts(new Date(ms))) if (x.type !== 'literal') p[x.type] = Number(x.value);
  return { y: p.year, mo: p.month, d: p.day, h: p.hour % 24, mi: p.minute, s: p.second };
}

/** The zone's offset from UTC at that instant, in minutes (UTC+4: 240). */
export function offsetMinutes(ms: number, tz: string): number {
  const p = partsIn(ms, tz);
  const asUtc = Date.UTC(p.y, p.mo - 1, p.d, p.h, p.mi, p.s);
  return Math.round((asUtc - Math.floor(ms / 1000) * 1000) / 60000);
}

export function offsetLabel(min: number, colon = true): string {
  const sign = min < 0 ? '-' : '+';
  const a = Math.abs(min);
  const hh = String(Math.floor(a / 60)).padStart(2, '0');
  const mm = String(a % 60).padStart(2, '0');
  return colon ? `${sign}${hh}:${mm}` : `${sign}${hh}${mm}`;
}

const p2 = (n: number) => String(n).padStart(2, '0');
const msPart = (ms: number) => {
  const r = ((ms % 1000) + 1000) % 1000;
  return r ? `.${String(r).padStart(3, '0')}` : '';
};

/** "2026-11-13 14:42:07" in the zone (milliseconds when there are any). */
export function wallClock(ms: number, tz: string): string {
  const p = partsIn(ms, tz);
  return `${p.y}-${p2(p.mo)}-${p2(p.d)} ${p2(p.h)}:${p2(p.mi)}:${p2(p.s)}${msPart(ms)}`;
}

/** "14:42:07" in the zone. */
export function timeOfDay(ms: number, tz: string): string {
  const p = partsIn(ms, tz);
  return `${p2(p.h)}:${p2(p.mi)}:${p2(p.s)}`;
}

/** "2026-11-13T10:42:07Z", with milliseconds when there are any. */
export function isoUtc(ms: number): string {
  return new Date(ms).toISOString().replace('.000Z', 'Z');
}

/** "2026-11-13T14:42:07+04:00" */
export function isoLocal(ms: number, tz: string): string {
  const p = partsIn(ms, tz);
  return `${p.y}-${p2(p.mo)}-${p2(p.d)}T${p2(p.h)}:${p2(p.mi)}:${p2(p.s)}${msPart(ms)}${offsetLabel(offsetMinutes(ms, tz))}`;
}

const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** "Fri, 13 Nov 2026 10:42:07 +0000" (UTC). */
export function rfc2822(ms: number): string {
  const d = new Date(ms);
  return `${DAYS[d.getUTCDay()]}, ${p2(d.getUTCDate())} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()} `
    + `${p2(d.getUTCHours())}:${p2(d.getUTCMinutes())}:${p2(d.getUTCSeconds())} +0000`;
}

/** "18 minutes ago", "in 42 minutes", "just now". */
export function relative(ms: number, now: number): string {
  const diff = ms - now;
  const a = Math.abs(diff);
  if (a < 5000) return 'just now';
  const units: [number, string][] = [
    [365.25 * 864e5, 'year'], [30.44 * 864e5, 'month'], [7 * 864e5, 'week'], [864e5, 'day'],
    [36e5, 'hour'], [6e4, 'minute'], [1e3, 'second'],
  ];
  for (const [size, name] of units) {
    if (a >= size) {
      const v = Math.floor(a / size);
      const w = `${v} ${name}${v === 1 ? '' : 's'}`;
      return diff < 0 ? `${w} ago` : `in ${w}`;
    }
  }
  return 'just now';
}

/** A length of time, short: "1.84 s", "30 s", "2 h 5 min", "3 days 4 h". */
export function duration(ms: number): string {
  const a = Math.abs(ms);
  const sign = ms < 0 ? '-' : '';
  if (a < 1) return `${sign}${+(a * 1000).toPrecision(3)} µs`;
  if (a < 1000) return `${sign}${+a.toPrecision(3)} ms`;
  if (a < 60_000) return `${sign}${+(a / 1000).toPrecision(3)} s`;
  if (a < 3_600_000) {
    const m = Math.floor(a / 60_000);
    const s = Math.round((a % 60_000) / 1000);
    return `${sign}${m} min${s ? ` ${s} s` : ''}`;
  }
  if (a < 86_400_000) {
    const h = Math.floor(a / 3_600_000);
    const m = Math.round((a % 3_600_000) / 60_000);
    return `${sign}${h} h${m ? ` ${m} min` : ''}`;
  }
  const d = Math.floor(a / 86_400_000);
  const h = Math.round((a % 86_400_000) / 3_600_000);
  return `${sign}${d} day${d === 1 ? '' : 's'}${h ? ` ${h} h` : ''}`;
}

export interface ParsedDate {
  ms: number;
  /** Whether the text named its zone; a date without one is read in the context's zone. */
  zoned: boolean;
  format: 'iso' | 'rfc2822' | 'clf';
}

/** Wall-clock fields read in a zone → an instant. */
export function fromZone(y: number, mo: number, d: number, h: number, mi: number, s: number, msx: number, tz: string): number {
  const guess = Date.UTC(y, mo - 1, d, h, mi, s, msx);
  // Two passes settle the offset across a DST change.
  let t = guess - offsetMinutes(guess, tz) * 60000;
  t = guess - offsetMinutes(t, tz) * 60000;
  return t;
}

function zoneMinutes(z: string): number {
  if (z === 'Z' || z === 'UTC' || z === 'GMT') return 0;
  const m = /^([+-])(\d{2}):?(\d{2})$/.exec(z);
  if (!m) return NaN;
  return (m[1] === '-' ? -1 : 1) * (Number(m[2]) * 60 + Number(m[3]));
}

const ISO_RE = /^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:[.,](\d{1,9}))?)?\s?(Z|[+-]\d{2}:?\d{2})?)?$/;
const RFC_RE = /^(?:(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun),\s+)?(\d{1,2})\s+(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+(\d{4})\s+(\d{2}):(\d{2})(?::(\d{2}))?\s+([+-]\d{4}|GMT|UTC|Z)$/;
const CLF_RE = /^(\d{1,2})\/(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\/(\d{4}):(\d{2}):(\d{2}):(\d{2})(?:\s([+-]\d{4}))?$/;

/** An ISO 8601, RFC 2822 or web-server (CLF) date. Null when it is none of those. */
export function parseDate(token: string, tz: string): ParsedDate | null {
  const t = token.trim();
  let m = ISO_RE.exec(t);
  if (m) {
    const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
    if (mo < 1 || mo > 12 || d < 1 || d > 31) return null;
    const h = Number(m[4] ?? 0), mi = Number(m[5] ?? 0), s = Number(m[6] ?? 0);
    if (h > 23 || mi > 59 || s > 60) return null;
    const msx = m[7] ? Number(m[7].padEnd(3, '0').slice(0, 3)) : 0;
    const dateOnly = m[4] === undefined;
    if (m[8]) {
      const off = zoneMinutes(m[8]);
      if (Number.isNaN(off)) return null;
      return { ms: Date.UTC(y, mo - 1, d, h, mi, s, msx) - off * 60000, zoned: true, format: 'iso' };
    }
    // A date alone is a calendar day: midnight UTC, as JavaScript reads it.
    if (dateOnly) return { ms: Date.UTC(y, mo - 1, d), zoned: false, format: 'iso' };
    return { ms: fromZone(y, mo, d, h, mi, s, msx, tz), zoned: false, format: 'iso' };
  }
  m = RFC_RE.exec(t);
  if (m) {
    const mo = MONTHS.indexOf(m[2]) + 1;
    const off = zoneMinutes(m[7]);
    return {
      ms: Date.UTC(Number(m[3]), mo - 1, Number(m[1]), Number(m[4]), Number(m[5]), Number(m[6] ?? 0)) - off * 60000,
      zoned: true, format: 'rfc2822',
    };
  }
  m = CLF_RE.exec(t);
  if (m) {
    const mo = MONTHS.indexOf(m[2]) + 1;
    const [y, d, h, mi, s] = [Number(m[3]), Number(m[1]), Number(m[4]), Number(m[5]), Number(m[6])];
    if (m[7]) return { ms: Date.UTC(y, mo - 1, d, h, mi, s) - zoneMinutes(m[7]) * 60000, zoned: true, format: 'clf' };
    return { ms: fromZone(y, mo, d, h, mi, s, 0, tz), zoned: false, format: 'clf' };
  }
  return null;
}

/** Patterns that find dates in a line of text (for Extract and value hints). */
export const DATE_PATTERN =
  /\b\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2}(?:[.,]\d{1,9})?)?(?:Z|[+-]\d{2}:?\d{2})?)?|\b(?:(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun),\s+)?\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{4}\s+\d{2}:\d{2}(?::\d{2})?\s+(?:[+-]\d{4}|GMT|UTC|Z)|\b\d{1,2}\/(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\/\d{4}:\d{2}:\d{2}:\d{2}(?:\s[+-]\d{4})?/g;

export const EPOCH_PATTERN = /\b\d{9,19}(?:\.\d{1,9})?\b/g;
