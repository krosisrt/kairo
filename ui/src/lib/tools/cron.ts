/**
 * Cron expressions (the five-field Unix form and the @daily-style macros):
 * what they mean in words, and when they next run.
 */
import { fromZone } from './time';

export interface Cron {
  minutes: number[];
  hours: number[];
  /** Days of the month, 1–31. */
  days: number[];
  /** Months, 1–12. */
  months: number[];
  /** Days of the week, 0 (Sunday) – 6. */
  weekdays: number[];
  /** Which day fields were restricted (cron ORs them when both are). */
  dayRestricted: boolean;
  weekdayRestricted: boolean;
  /** The fields as written. */
  fields: string[];
}

const MACROS: Record<string, string> = {
  '@yearly': '0 0 1 1 *', '@annually': '0 0 1 1 *', '@monthly': '0 0 1 * *',
  '@weekly': '0 0 * * 0', '@daily': '0 0 * * *', '@midnight': '0 0 * * *', '@hourly': '0 * * * *',
};
const MONTH_NAMES = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
const DAY_NAMES = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];

function field(src: string, lo: number, hi: number, names?: string[], nameBase = 0): number[] | null {
  const out = new Set<number>();
  const val = (t: string): number | null => {
    if (/^\d+$/.test(t)) return Number(t);
    const i = names ? names.indexOf(t.toUpperCase()) : -1;
    return i >= 0 ? i + nameBase : null;
  };
  for (const part of src.split(',')) {
    const m = /^(\*|[\w]+(?:-[\w]+)?)(?:\/(\d+))?$/.exec(part);
    if (!m) return null;
    const step = m[2] ? Number(m[2]) : 1;
    if (step < 1) return null;
    let a: number, b: number;
    if (m[1] === '*') {
      a = lo; b = hi;
    } else if (m[1].includes('-')) {
      const [x, y] = m[1].split('-').map(val);
      if (x === null || y === null) return null;
      a = x; b = y;
    } else {
      const x = val(m[1]);
      if (x === null) return null;
      a = x;
      b = m[2] ? hi : x;
    }
    if (a < lo || b > hi || a > b) return null;
    for (let v = a; v <= b; v += step) out.add(v);
  }
  return [...out].sort((x, y) => x - y);
}

export function parseCron(expr: string): Cron | null {
  let t = expr.trim();
  if (MACROS[t.toLowerCase()]) t = MACROS[t.toLowerCase()];
  const f = t.split(/\s+/);
  if (f.length !== 5) return null;
  const minutes = field(f[0], 0, 59);
  const hours = field(f[1], 0, 23);
  const days = field(f[2], 1, 31);
  const months = field(f[3], 1, 12, MONTH_NAMES, 1);
  let weekdays = field(f[4], 0, 7, DAY_NAMES, 0);
  if (!minutes || !hours || !days || !months || !weekdays) return null;
  weekdays = [...new Set(weekdays.map((d) => d % 7))].sort((a, b) => a - b);
  return {
    minutes, hours, days, months, weekdays,
    dayRestricted: f[2] !== '*' && f[2] !== '?',
    weekdayRestricted: f[4] !== '*' && f[4] !== '?',
    fields: f,
  };
}

const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const p2 = (n: number) => String(n).padStart(2, '0');

/** "1, 2 and 5"; runs of three or more as "1–5". */
function list(vals: number[], name: (v: number) => string = String): string {
  const runs: string[] = [];
  for (let i = 0; i < vals.length; ) {
    let j = i;
    while (j + 1 < vals.length && vals[j + 1] === vals[j] + 1) j++;
    if (j - i >= 2) runs.push(`${name(vals[i])}–${name(vals[j])}`);
    else for (let k = i; k <= j; k++) runs.push(name(vals[k]));
    i = j + 1;
  }
  return runs.length <= 1 ? runs.join('') : `${runs.slice(0, -1).join(', ')} and ${runs.at(-1)}`;
}

/** The step of an evenly spaced field that starts at its minimum ("*\/15" → 15), else 0. */
function everyStep(src: string): number {
  const m = /^(?:\*|0)\/(\d+)$/.exec(src);
  return m ? Number(m[1]) : 0;
}

/** The schedule in plain English. */
export function describeCron(c: Cron): string {
  const [fm, fh] = c.fields;
  let time: string;
  const mStep = everyStep(fm);
  const hStep = everyStep(fh);
  if (fm === '*' && fh === '*') time = 'Every minute';
  else if (mStep && fh === '*') time = `Every ${mStep} minutes`;
  else if (fm === '*') time = `Every minute during hour ${list(c.hours)}`;
  else if (c.minutes.length === 1 && c.hours.length <= 4 && !hStep && fh !== '*') {
    time = `At ${list(c.hours.map((h) => c.minutes[0] + h * 60), (v) => `${p2(Math.floor(v / 60))}:${p2(v % 60)}`)}`;
  } else if (c.minutes.length === 1 && fh === '*') time = `At minute ${c.minutes[0]} of every hour`;
  else if (c.minutes.length === 1 && hStep) time = `At minute ${c.minutes[0]} of every ${hStep === 1 ? '' : `${ordinal(hStep)} `}hour`;
  else {
    time = `At minute ${mStep ? `every ${mStep}` : list(c.minutes)}`;
    if (fh !== '*') time += ` past hour ${hStep ? `every ${hStep}` : list(c.hours)}`;
  }
  const parts: string[] = [time];
  const dom = c.dayRestricted ? `on day ${list(c.days)} of the month` : '';
  const dow = c.weekdayRestricted ? `on ${list(c.weekdays, (d) => WEEKDAYS[d])}` : '';
  if (dom && dow) parts.push(`${dom}, or ${dow}`);
  else if (dom || dow) parts.push(dom || dow);
  if (c.fields[3] !== '*') parts.push(`in ${list(c.months, (m) => MONTHS[m - 1])}`);
  return parts.join(', ');
}

function ordinal(n: number): string {
  const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : ({ 1: 'st', 2: 'nd', 3: 'rd' } as Record<number, string>)[n % 10] ?? 'th';
  return `${n}${s}`;
}

/** The next `count` run times after `from` (ms), read in the zone. */
export function nextRuns(c: Cron, from: number, tz: string, count = 5): number[] {
  const out: number[] = [];
  // Walk calendar days in the zone (up to ~5 years: Feb 29 on a Monday is rare but real).
  const start = new Date(from);
  const fmt = new Intl.DateTimeFormat('en-US', { timeZone: tz, year: 'numeric', month: 'numeric', day: 'numeric' });
  const p: Record<string, number> = {};
  for (const x of fmt.formatToParts(start)) if (x.type !== 'literal') p[x.type] = Number(x.value);
  let day = Date.UTC(p.year, p.month - 1, p.day);
  for (let i = 0; i < 366 * 5 && out.length < count; i++, day += 864e5) {
    const d = new Date(day);
    const mo = d.getUTCMonth() + 1, dd = d.getUTCDate(), wd = d.getUTCDay();
    if (!c.months.includes(mo)) continue;
    const domOk = c.days.includes(dd);
    const dowOk = c.weekdays.includes(wd);
    const ok = c.dayRestricted && c.weekdayRestricted ? domOk || dowOk : domOk && dowOk;
    if (!ok) continue;
    for (const h of c.hours) {
      for (const m of c.minutes) {
        const t = fromZone(d.getUTCFullYear(), mo, dd, h, m, 0, 0, tz);
        if (t > from && out.length < count) out.push(t);
      }
    }
  }
  return out;
}
