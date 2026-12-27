/**
 * Inspectors: recognise a value and describe it on a card (the Inspect
 * popover). Each has a pattern that finds candidates in a line of text, so the
 * same definition serves the popover, Extract Matches and the value hints.
 *
 * Order matters: when several recognise the value under the cursor, the first
 * one's card is shown and the others are offered beside it.
 */
import type { Badge, Card, CardAction, Ctx, Fact, Section } from './types';
import { stem } from './types';
import { parseExact, stringifyExact } from './exactJson';
import { base64Alphabet, fromBase64, hexDump, humanBytes, printableShare, toHex, utf8Text } from './bytes';
import {
  DATE_PATTERN, EPOCH_PATTERN, UNIT_NAMES, formatEpoch, isoLocal, isoUtc, offsetLabel, offsetMinutes,
  parseDate, parseEpoch, plausible, relative, rfc2822, timeOfDay, wallClock, duration,
} from './time';
import {
  IPV4_PATTERN, IPV6_PATTERN, expandIPv6, formatIPv4, formatIPv6, parseCidr4, parseIPv6, scope4, scope6,
} from './net';
import { COLOR_PATTERN, contrast, parseColor, toHexColor, toHslString, toRgbString, wcagGrade } from './color';
import { UUID_PATTERN, parseUuid } from './uuid';
import { HASH_PATTERN, hashShape } from './hash';
import {
  HTTP_STATUS, NUMBER_PATTERN, binaryGrouped, durationMs, grouped, parseNumber, sizeBytes, unixMode,
} from './number';
import { describeCron, nextRuns, parseCron } from './cron';
import { INVISIBLE_GLOBAL, charName, cleanInvisibles, countLineEndings, findInvisibles } from './chars';

export interface Inspector {
  id: string;
  /** What it recognises, for menus and Extract ("Unix time", "IPv4 address"). */
  title: string;
  /** Finds candidates in a line (global). */
  pattern: RegExp;
  /** Clean up a pattern match (trailing punctuation after a URL, say). */
  trim?: (match: string) => string;
  /** A card for the value, or null when it isn't one of these. */
  inspect(value: string, ctx: Ctx): Card | null;
  /**
   * A short label shown after the value in the text (the value hints), or null.
   * `before` is the text just ahead of it on the line.
   */
  hint?(value: string, ctx: Ctx, before: string): string | null;
  /** Listed under Extract Matches. */
  extract?: boolean;
}

const tzLabel = (ms: number, ctx: Ctx) => `Local (${offsetLabel(offsetMinutes(ms, ctx.tz))})`;

/** UTC, local, relative: the rows every time shares. */
function timeFacts(ms: number, ctx: Ctx): Fact[] {
  return [
    { label: 'UTC', value: wallClock(ms, 'UTC') },
    { label: tzLabel(ms, ctx), value: wallClock(ms, ctx.tz), note: ctx.tz },
    { label: 'Relative', value: relative(ms, ctx.now), copy: false },
  ];
}

/** "14:42:07", or the date too when it isn't today. */
function shortTime(ms: number, ctx: Ctx): string {
  const day = (t: number) => wallClock(t, ctx.tz).slice(0, 10);
  return day(ms) === day(ctx.now) ? timeOfDay(ms, ctx.tz) : wallClock(ms, ctx.tz).slice(0, 16);
}

// ── JWT ──────────────────────────────────────────────────────────────────────

const TIME_CLAIMS = new Set(['iat', 'exp', 'nbf', 'auth_time', 'updated_at']);

function decodeJsonPart(part: string): Record<string, unknown> | null {
  const bytes = fromBase64(part);
  if (!bytes) return null;
  const t = utf8Text(bytes);
  if (t === null) return null;
  try {
    const v = parseExact(t).value;
    return v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

export function decodeJwt(token: string): { header: Record<string, unknown>; payload: Record<string, unknown>; signature: string } | null {
  const m = /^([A-Za-z0-9_-]+)\.([A-Za-z0-9_-]+)\.([A-Za-z0-9_-]*)$/.exec(token.trim());
  if (!m) return null;
  const header = decodeJsonPart(m[1]);
  const payload = decodeJsonPart(m[2]);
  if (!header || !payload || typeof header.alg !== 'string') return null;
  return { header, payload, signature: m[3] };
}

function claimFacts(obj: Record<string, unknown>, ctx: Ctx): Fact[] {
  return Object.entries(obj).map(([k, v]) => {
    const value = typeof v === 'string' ? v : stringifyExact(v);
    const f: Fact = { label: k, value };
    if (TIME_CLAIMS.has(k) && typeof v === 'number' && plausible(v * 1000)) {
      f.note = `${wallClock(v * 1000, 'UTC')} UTC · ${relative(v * 1000, ctx.now)}`;
    }
    return f;
  });
}

const jwt: Inspector = {
  id: 'jwt',
  title: 'JSON Web Token',
  pattern: /\beyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]*/g,
  extract: true,
  inspect(value, ctx) {
    const t = decodeJwt(value);
    if (!t) return null;
    const badges: Badge[] = [{ text: String(t.header.alg) }];
    const exp = t.payload.exp;
    const nbf = t.payload.nbf;
    if (typeof exp === 'number') {
      const left = exp * 1000 - ctx.now;
      badges.push(left > 0
        ? { text: `expires ${relative(exp * 1000, ctx.now)}`, tone: left < 36e5 ? 'warn' : 'ok' }
        : { text: `expired ${relative(exp * 1000, ctx.now)}`, tone: 'bad' });
    } else {
      badges.push({ text: 'no expiry' });
    }
    if (typeof nbf === 'number' && nbf * 1000 > ctx.now) badges.push({ text: `not valid until ${relative(nbf * 1000, ctx.now)}`, tone: 'warn' });
    const json = stringifyExact({ header: t.header, payload: t.payload }, ctx.tabSize || 2);
    return {
      id: 'jwt',
      title: 'JSON Web Token',
      badges,
      sections: [
        { title: 'Payload', facts: claimFacts(t.payload, ctx) },
        { title: 'Header', facts: claimFacts(t.header, ctx) },
      ],
      warning: t.signature ? 'Signature not checked' : 'Unsigned token',
      doc: { name: `${stem(ctx.fileName)}-jwt.json`, text: json + '\n', note: 'JWT header and payload, decoded · signature not checked' },
    };
  },
};

// ── URL ──────────────────────────────────────────────────────────────────────

const safeDecode = (s: string) => {
  try {
    return decodeURIComponent(s.replace(/\+/g, ' '));
  } catch {
    return s;
  }
};

const url: Inspector = {
  id: 'url',
  title: 'URL',
  pattern: /\b[a-zA-Z][a-zA-Z0-9+.-]{1,15}:\/\/[^\s"'<>`]+/g,
  trim: (m) => {
    let s = m.replace(/[.,;:!?'"]+$/, '');
    // A closing bracket belongs to the URL only when it opened inside it.
    for (const [o, c] of [['(', ')'], ['[', ']'], ['{', '}']]) {
      while (s.endsWith(c) && s.split(c).length > s.split(o).length) s = s.slice(0, -1);
    }
    return s;
  },
  extract: true,
  inspect(value) {
    if (!/^[a-z][a-z0-9+.-]*:\/\/\S+$/i.test(value)) return null;
    let u: URL;
    try {
      u = new URL(value);
    } catch {
      return null;
    }
    const facts: Fact[] = [{ label: 'Scheme', value: u.protocol.replace(/:$/, '') }];
    if (u.username) facts.push({ label: 'User', value: safeDecode(u.username) });
    if (u.password) facts.push({ label: 'Password', value: '••••••', copy: safeDecode(u.password), note: 'click to copy' });
    facts.push({ label: 'Host', value: u.hostname });
    if (u.port) facts.push({ label: 'Port', value: u.port });
    facts.push({ label: 'Path', value: safeDecode(u.pathname) });
    const params: Fact[] = [];
    u.searchParams.forEach((v, k) => params.push({ label: k, value: v }));
    const sections: Section[] = [{ facts }];
    if (params.length) sections.push({ title: 'Query', facts: params });
    if (u.hash) sections.push({ facts: [{ label: 'Fragment', value: safeDecode(u.hash.slice(1)) }] });
    const decoded = safeDecode(value);
    const actions: CardAction[] = decoded !== value ? [{ label: 'Replace with Decoded', text: decoded }] : [];
    return {
      id: 'url',
      title: 'URL',
      badges: [{ text: params.length ? `${params.length} parameter${params.length === 1 ? '' : 's'}` : u.protocol.replace(/:$/, '') }],
      sections,
      actions,
    };
  },
};

// ── UUID ─────────────────────────────────────────────────────────────────────

const uuid: Inspector = {
  id: 'uuid',
  title: 'UUID',
  pattern: UUID_PATTERN,
  extract: true,
  inspect(value, ctx) {
    const u = parseUuid(value);
    if (!u) return null;
    if (u.nil || u.max) {
      return { id: 'uuid', title: 'UUID', badges: [{ text: u.nil ? 'nil' : 'max' }], sections: [{ facts: [{ label: 'Value', value: u.nil ? 'Nil UUID (all zeros)' : 'Max UUID (all ones)', copy: false }] }] };
    }
    const facts: Fact[] = [
      { label: 'Version', value: `v${u.version}`, note: ({ 1: 'time + MAC', 3: 'MD5 of a name', 4: 'random', 5: 'SHA-1 of a name', 6: 'time, sortable', 7: 'Unix time, sortable', 8: 'custom' } as Record<number, string>)[u.version] },
      { label: 'Variant', value: u.variant },
    ];
    if (u.time !== undefined && plausible(u.time)) facts.push({ label: 'Created (UTC)', value: wallClock(u.time, 'UTC') }, { label: 'Relative', value: relative(u.time, ctx.now), copy: false });
    const lower = value.toLowerCase();
    return {
      id: 'uuid',
      title: 'UUID',
      badges: [{ text: `v${u.version}` }],
      sections: [{ facts }],
      actions: [value === lower ? { label: 'Uppercase', text: value.toUpperCase() } : { label: 'Lowercase', text: lower }],
    };
  },
};

// ── IP addresses ─────────────────────────────────────────────────────────────

const ipv4: Inspector = {
  id: 'ipv4',
  title: 'IPv4 address',
  pattern: IPV4_PATTERN,
  extract: true,
  inspect(value) {
    const r = parseCidr4(value);
    if (!r) return null;
    const isRange = value.includes('/');
    const facts: Fact[] = [{ label: 'Scope', value: scope4(r.addr), copy: false }];
    if (isRange) {
      facts.push(
        { label: 'Network', value: `${formatIPv4(r.network)}/${r.bits}` },
        { label: 'Netmask', value: formatIPv4(r.mask) },
        { label: 'Wildcard', value: formatIPv4(~r.mask >>> 0) },
        { label: 'First host', value: formatIPv4(r.first) },
        { label: 'Last host', value: formatIPv4(r.last) },
        { label: 'Broadcast', value: formatIPv4(r.broadcast) },
        { label: 'Hosts', value: grouped(r.hosts) },
      );
      if (r.network !== r.addr) facts.push({ label: 'Note', value: `${formatIPv4(r.addr)} is not the network address`, tone: 'warn', copy: false });
    } else {
      facts.push({ label: 'Integer', value: String(r.addr) }, { label: 'Hex', value: '0x' + r.addr.toString(16).padStart(8, '0') });
    }
    return {
      id: 'ipv4',
      title: isRange ? 'IPv4 range' : 'IPv4 address',
      badges: [{ text: isRange ? `/${r.bits}` : scope4(r.addr).split(' ')[0] }],
      sections: [{ facts }],
    };
  },
};

const ipv6: Inspector = {
  id: 'ipv6',
  title: 'IPv6 address',
  pattern: IPV6_PATTERN,
  extract: true,
  inspect(value) {
    const a = parseIPv6(value);
    if (!a) return null;
    // "std::" in C++ parses as an address; ask for two groups of digits at least.
    const addr = value.split('%')[0].split('/')[0];
    if (addr !== '::' && addr !== '::1' && addr.split(':').filter(Boolean).length < 2) return null;
    const short = formatIPv6(a.groups);
    const facts: Fact[] = [
      { label: 'Scope', value: scope6(a.groups), copy: false },
      { label: 'Compressed', value: short },
      { label: 'Expanded', value: expandIPv6(a.groups) },
    ];
    if (a.zone) facts.push({ label: 'Zone', value: a.zone });
    if (a.prefix !== undefined) facts.push({ label: 'Prefix', value: `/${a.prefix}`, note: a.prefix <= 64 ? `${2 ** (64 - a.prefix)} /64 networks` : undefined });
    if (scope6(a.groups) === 'IPv4-mapped') facts.push({ label: 'IPv4', value: formatIPv4(((a.groups[6] << 16) >>> 0) + a.groups[7]) });
    return {
      id: 'ipv6',
      title: 'IPv6 address',
      badges: [{ text: scope6(a.groups).split(' ')[0] }],
      sections: [{ facts }],
      actions: short !== value.split('%')[0].split('/')[0] ? [{ label: 'Replace with Compressed', text: short + (a.zone ? `%${a.zone}` : '') + (a.prefix !== undefined ? `/${a.prefix}` : '') }] : [],
    };
  },
};

// ── Dates and times ──────────────────────────────────────────────────────────

const date: Inspector = {
  id: 'date',
  title: 'Date and time',
  pattern: DATE_PATTERN,
  extract: true,
  inspect(value, ctx) {
    const d = parseDate(value, ctx.tz);
    if (!d) return null;
    const ms = d.ms;
    const badges: Badge[] = [{ text: d.format === 'iso' ? 'ISO 8601' : d.format === 'rfc2822' ? 'RFC 2822' : 'web server log' }];
    if (!d.zoned) badges.push({ text: `no zone: read as ${ctx.tz}`, tone: 'warn' });
    return {
      id: 'date',
      title: 'Date and time',
      badges,
      sections: [{
        facts: [
          ...timeFacts(ms, ctx),
          { label: 'Unix seconds', value: String(Math.floor(ms / 1000)) },
          { label: 'Unix ms', value: String(ms) },
          { label: 'RFC 2822', value: rfc2822(ms) },
        ],
      }],
      actions: [
        { label: 'Replace with Unix Seconds', text: String(Math.floor(ms / 1000)), toolId: 'time.toEpochSeconds' },
        { label: 'Replace with Unix ms', text: String(ms), toolId: 'time.toEpochMs' },
        ...(value !== isoUtc(ms) ? [{ label: 'Replace with ISO (UTC)', text: isoUtc(ms), toolId: 'time.dateToIso' }] : []),
      ],
    };
  },
  hint(value, ctx) {
    const d = parseDate(value, ctx.tz);
    if (!d || !d.zoned) return null;
    // Only worth a hint when the local reading differs from what is written.
    return offsetMinutes(d.ms, ctx.tz) === 0 ? null : shortTime(d.ms, ctx);
  },
};

const epoch: Inspector = {
  id: 'epoch',
  title: 'Unix time',
  pattern: EPOCH_PATTERN,
  extract: true,
  inspect(value, ctx) {
    const e = parseEpoch(value);
    if (!e) return null;
    const { ms, unit } = e;
    const other: Fact = unit === 's'
      ? { label: 'Milliseconds', value: String(ms) }
      : { label: 'Seconds', value: formatEpoch(ms, 's') };
    return {
      id: 'epoch',
      title: 'Unix time',
      badges: [{ text: UNIT_NAMES[unit] }],
      sections: [{ facts: [...timeFacts(ms, ctx), { label: 'ISO 8601', value: isoUtc(ms) }, other] }],
      actions: [
        { label: 'Replace with ISO (UTC)', text: isoUtc(ms), toolId: 'time.toIso' },
        { label: 'Replace with ISO (local)', text: isoLocal(ms, ctx.tz), toolId: 'time.toIsoLocal' },
      ],
    };
  },
  hint(value, ctx) {
    const e = parseEpoch(value);
    return e ? shortTime(e.ms, ctx) : null;
  },
};

// ── Colours ──────────────────────────────────────────────────────────────────

const WHITE = { r: 255, g: 255, b: 255, a: 1 };
const BLACK = { r: 0, g: 0, b: 0, a: 1 };

const color: Inspector = {
  id: 'color',
  title: 'Colour',
  pattern: COLOR_PATTERN,
  inspect(value) {
    const c = parseColor(value);
    if (!c) return null;
    const hex = toHexColor(c), rgb = toRgbString(c), hsl = toHslString(c);
    const cw = contrast(c, WHITE), cb = contrast(c, BLACK);
    const actions: CardAction[] = [];
    if (value.toLowerCase() !== hex) actions.push({ label: 'Replace with Hex', text: hex });
    if (!value.startsWith('rgb')) actions.push({ label: 'Replace with rgb()', text: rgb });
    if (!value.startsWith('hsl')) actions.push({ label: 'Replace with hsl()', text: hsl });
    return {
      id: 'color',
      title: 'Colour',
      badges: [{ text: c.a < 1 ? `alpha ${c.a}` : 'opaque' }],
      sections: [{
        facts: [
          { label: 'Hex', value: hex, swatch: hex },
          { label: 'rgb()', value: rgb },
          { label: 'hsl()', value: hsl },
          { label: 'On white', value: `${cw.toFixed(2)} : 1`, note: wcagGrade(cw), copy: false },
          { label: 'On black', value: `${cb.toFixed(2)} : 1`, note: wcagGrade(cb), copy: false },
        ],
      }],
      actions,
    };
  },
};

// ── Encoded text ─────────────────────────────────────────────────────────────

const hash: Inspector = {
  id: 'hash',
  title: 'Hex digest',
  pattern: HASH_PATTERN,
  extract: true,
  inspect(value) {
    const kind = hashShape(value);
    if (!kind) return null;
    return {
      id: 'hash',
      title: 'Hex digest',
      badges: [{ text: `probably ${kind}` }],
      sections: [{
        facts: [
          { label: 'Length', value: `${value.length} hex digits`, note: `${value.length * 4} bits`, copy: false },
          { label: 'Shape of', value: kind, note: 'a guess from the length', copy: false },
        ],
      }],
      actions: [value === value.toLowerCase() ? { label: 'Uppercase', text: value.toUpperCase() } : { label: 'Lowercase', text: value.toLowerCase() }],
    };
  },
};

const percent: Inspector = {
  id: 'percent',
  title: 'URL-encoded text',
  pattern: /[^\s"'<>`]*%[0-9a-fA-F]{2}[^\s"'<>`]*/g,
  inspect(value) {
    if (!/%[0-9a-f]{2}/i.test(value)) return null;
    let decoded: string;
    try {
      decoded = decodeURIComponent(value.replace(/\+/g, ' '));
    } catch {
      return null;
    }
    if (decoded === value) return null;
    return {
      id: 'percent',
      title: 'URL-encoded text',
      badges: [{ text: '%xx' }],
      sections: [{ facts: [{ label: 'Decoded', value: decoded }] }],
      actions: [{ label: 'Replace with Decoded', text: decoded, toolId: 'url.decode' }],
    };
  },
};

/** Base64 that decodes to text (or JSON); binary only when it was selected on purpose. */
export function decodeBase64Text(value: string): { text: string; json: unknown } | null {
  const bytes = fromBase64(value);
  if (!bytes || !bytes.length) return null;
  const t = utf8Text(bytes);
  if (t === null || printableShare(t) < 0.9) return null;
  let json: unknown = undefined;
  try {
    const v = parseExact(t).value;
    if (v && typeof v === 'object') json = v;
  } catch {
    // not JSON
  }
  return { text: t, json };
}

const base64: Inspector = {
  id: 'base64',
  title: 'Base64',
  pattern: /[A-Za-z0-9+/_-]{8,}={0,2}/g,
  inspect(value, ctx) {
    const alpha = base64Alphabet(value);
    if (!alpha || value.replace(/=+$/, '').length < 8) return null;
    // Plain words and numbers decode too; demand a mix that real Base64 has.
    if (!/[A-Z]/.test(value) || !/[a-z]/.test(value) || (!/\d/.test(value) && value.length < 16)) return null;
    const bytes = fromBase64(value)!;
    const dec = decodeBase64Text(value);
    const badges: Badge[] = [{ text: alpha === 'url' ? 'URL alphabet' : 'standard' }];
    const name = stem(ctx.fileName);
    if (dec) {
      const pretty = dec.json !== undefined ? stringifyExact(dec.json, ctx.tabSize || 2) : dec.text;
      badges.push({ text: dec.json !== undefined ? 'JSON inside' : 'UTF-8 text', tone: 'ok' });
      const facts: Fact[] = [
        { label: dec.json !== undefined ? 'JSON' : 'Text', value: dec.json !== undefined ? stringifyExact(dec.json) : dec.text },
        { label: 'Bytes', value: String(bytes.length), copy: false },
      ];
      if (dec.json === undefined && /^[^:\s]{1,64}:[^\s]{1,128}$/.test(dec.text)) {
        facts.push({ label: 'Looks like', value: 'user:password (HTTP Basic auth)', copy: false, tone: 'warn' });
      }
      return {
        id: 'base64', title: 'Base64', badges, sections: [{ facts }],
        actions: [{ label: 'Replace with Decoded', text: dec.text }],
        doc: pretty.length > 200 || pretty.includes('\n')
          ? { name: `${name}-decoded.${dec.json !== undefined ? 'json' : 'txt'}`, text: pretty + '\n', note: 'Base64, decoded' }
          : undefined,
      };
    }
    // Binary: only worth a card for a long enough run (short ones are usually words).
    if (value.length < 16) return null;
    badges.push({ text: 'binary' });
    return {
      id: 'base64', title: 'Base64', badges,
      sections: [{ facts: [
        { label: 'Bytes', value: String(bytes.length), copy: false },
        { label: 'Hex', value: toHex(bytes.subarray(0, 24), ' ') + (bytes.length > 24 ? ' …' : '') , copy: toHex(bytes) },
      ] }],
      doc: { name: `${name}-decoded.hex.txt`, text: hexDump(bytes) + '\n', note: `Base64, decoded · ${bytes.length} bytes` },
    };
  },
};

// ── Schedules and numbers ────────────────────────────────────────────────────

const cron: Inspector = {
  id: 'cron',
  title: 'Cron schedule',
  // Only the macros are found in running text; a five-field entry is read from its crontab line.
  pattern: /@(?:yearly|annually|monthly|weekly|daily|midnight|hourly)\b/g,
  inspect(value, ctx) {
    const c = parseCron(value);
    if (!c) return null;
    const runs = nextRuns(c, ctx.now, ctx.tz, 5);
    return {
      id: 'cron',
      title: 'Cron schedule',
      badges: [{ text: value.trim().startsWith('@') ? value.trim() : '5 fields' }],
      sections: [
        { facts: [{ label: 'Runs', value: describeCron(c) }] },
        {
          title: `Next runs (${ctx.tz})`,
          facts: runs.map((t, i) => ({ label: `${i + 1}`, value: wallClock(t, ctx.tz).slice(0, 16), note: relative(t, ctx.now) })),
        },
      ],
    };
  },
};

const number: Inspector = {
  id: 'number',
  title: 'Number',
  pattern: NUMBER_PATTERN,
  inspect(value) {
    const n = parseNumber(value);
    if (!n) return null;
    const facts: Fact[] = [];
    const badges: Badge[] = [];
    if (n.kind === 'duration') {
      const ms = durationMs(n);
      badges.push({ text: 'duration' });
      facts.push(
        { label: 'Duration', value: duration(ms) },
        { label: 'Milliseconds', value: grouped(+ms.toPrecision(12)) },
        { label: 'Seconds', value: String(+(ms / 1000).toPrecision(12)) },
      );
    } else if (n.kind === 'size') {
      const b = sizeBytes(n);
      badges.push({ text: 'size' });
      facts.push({ label: 'Bytes', value: grouped(Math.round(b)) }, { label: 'Binary units', value: humanBytes(b) }, { label: 'Decimal units', value: decimalSize(b) });
    } else if (n.int !== null) {
      const i = n.int;
      badges.push({ text: `${(i < 0n ? -i : i).toString(2).length} bits` });
      facts.push(
        { label: 'Decimal', value: grouped(i), copy: i.toString() },
        { label: 'Hex', value: '0x' + i.toString(16) },
        { label: 'Binary', value: binaryGrouped(i), copy: '0b' + i.toString(2) },
        { label: 'Octal', value: '0o' + i.toString(8) },
      );
      if (i >= 1024n && i < 2n ** 60n) facts.push({ label: 'As bytes', value: humanBytes(Number(i)), copy: false });
      if (i >= 1000n && i < 10n ** 13n) facts.push({ label: 'As ms', value: duration(Number(i)), copy: false });
      const status = HTTP_STATUS[Number(i)];
      if (n.base === 10 && status && /^\d{3}$/.test(value)) facts.push({ label: 'HTTP status', value: `${value} ${status}`, copy: false });
      const mode = n.base === 10 && (/^0[0-7]{3,4}$/.test(value) || COMMON_MODES.has(value)) ? unixMode(value) : null;
      if (mode) facts.push({ label: 'Unix mode', value: mode, copy: false });
    } else {
      badges.push({ text: 'decimal' });
      facts.push({ label: 'Value', value: String(n.value) }, { label: 'Scientific', value: n.value.toExponential() });
    }
    return { id: 'number', title: 'Number', badges, sections: [{ facts }] };
  },
  hint(value, _ctx, before) {
    const n = parseNumber(value);
    if (!n) return null;
    if (n.kind === 'duration') {
      const ms = durationMs(n);
      // "1840ms" → "1.84 s"; "30 s" needs no help.
      return ms >= 1000 && (n.unit === 'ms' || n.unit === 'us' || n.unit === 'µs' || n.unit === 'ns') ? duration(ms) : null;
    }
    if (n.kind === 'plain' && n.int !== null && n.int >= 10_000n && /(?:bytes?|size|length|len|mem(?:ory)?|rss|heap)[=:\s]\s*$/i.test(before)) {
      return humanBytes(Number(n.int));
    }
    return null;
  },
};

/** Three-digit modes common enough to mention without a leading 0. */
const COMMON_MODES = new Set(['400', '440', '444', '555', '600', '640', '644', '660', '664', '700', '711', '750', '755', '770', '775', '777']);

function decimalSize(b: number): string {
  const u = ['B', 'kB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  let v = b;
  while (v >= 1000 && i < u.length - 1) {
    v /= 1000;
    i++;
  }
  return i ? `${+v.toPrecision(3)} ${u[i]}` : `${b} B`;
}

const email: Inspector = {
  id: 'email',
  title: 'Email address',
  pattern: /\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b/g,
  extract: true,
  inspect(value) {
    const m = /^([A-Za-z0-9._%+-]+)@([A-Za-z0-9.-]+\.[A-Za-z]{2,})$/.exec(value);
    if (!m) return null;
    const [user, tag] = m[1].split('+');
    const facts: Fact[] = [{ label: 'User', value: user }, { label: 'Domain', value: m[2] }];
    if (tag !== undefined) facts.push({ label: 'Tag', value: tag });
    return { id: 'email', title: 'Email address', badges: [], sections: [{ facts }] };
  },
};

const invisible: Inspector = {
  id: 'invisible',
  title: 'Invisible characters',
  pattern: INVISIBLE_GLOBAL,
  inspect(value) {
    if (value.length > 200_000) return null;
    const found = findInvisibles(value);
    if (!found.length) return null;
    const multi = value.includes('\n') || value.includes('\r');
    const facts: Fact[] = found.map((f) => {
      const n = charName(f.code);
      return {
        label: `U+${f.code.toString(16).toUpperCase().padStart(4, '0')}`,
        value: `${n.short} · ${n.name}`,
        note: `×${f.count}${multi ? ` · first at ${f.line}:${f.col}` : ''}`,
        copy: String.fromCharCode(f.code),
      };
    });
    const sections: Section[] = [{ facts }];
    if (multi) {
      const e = countLineEndings(value);
      const parts = [e.lf && `${e.lf} LF`, e.crlf && `${e.crlf} CRLF`, e.cr && `${e.cr} CR`].filter(Boolean);
      if (parts.length) sections.push({ facts: [{ label: 'Line endings', value: parts.join(' · '), copy: false, tone: parts.length > 1 ? 'warn' : undefined }] });
    }
    const total = found.reduce((a, f) => a + f.count, 0);
    return {
      id: 'invisible',
      title: 'Invisible characters',
      badges: [{ text: `${total} found`, tone: 'warn' }],
      sections,
      actions: [{ label: 'Remove Them', text: cleanInvisibles(value), toolId: 'text.cleanInvisibles' }],
    };
  },
};

/** In the order they are tried. */
export const INSPECTORS: Inspector[] = [
  jwt, url, email, uuid, ipv4, ipv6, date, epoch, color, cron, hash, percent, base64, number, invisible,
];

export function inspectorById(id: string): Inspector | undefined {
  return INSPECTORS.find((i) => i.id === id);
}

// ── Finding the value ────────────────────────────────────────────────────────

export interface Found {
  /** Offsets in the text searched (a line, or the selection). */
  from: number;
  to: number;
  text: string;
  card: Card;
}

/** Cron needs whole-line context: a crontab entry's command follows the schedule. */
function cronLine(line: string): string | null {
  const t = line.trim();
  if (!t || t.startsWith('#')) return null;
  const macro = /^(@\w+)/.exec(t);
  if (macro) return macro[1];
  const f = t.split(/\s+/);
  return f.length >= 5 ? f.slice(0, 5).join(' ') : null;
}

/**
 * The cards for an explicit selection: the whole selection must be the value
 * (outer whitespace and one pair of quotes aside). Best first.
 */
export function inspectSelection(selection: string, ctx: Ctx): Card[] {
  let v = selection.trim();
  const q = /^(["'`])(.*)\1$/s.exec(v);
  if (q) v = q[2];
  if (!v || v.length > 64 * 1024) return [];
  const out: Card[] = [];
  for (const ins of INSPECTORS) {
    try {
      const c = ins.inspect(v, ctx);
      if (c) out.push(c);
    } catch {
      // A bad value is just not this kind.
    }
  }
  return out;
}

/**
 * The value at `col` in a line (no selection): each inspector's pattern is run
 * over the line and the match that covers the column is tried. Best first; one
 * card per inspector.
 */
export function inspectAt(line: string, col: number, ctx: Ctx): Found[] {
  const out: Found[] = [];
  const isCrontab = /cron/i.test(ctx.fileName);
  for (const ins of INSPECTORS) {
    if (ins.id === 'cron') {
      if (!isCrontab) continue;
      const v = cronLine(line);
      if (!v) continue;
      const from = line.indexOf(v.split(/\s+/)[0]);
      const card = safeInspect(ins, v, ctx);
      if (card && col >= from) out.push({ from, to: from + v.length, text: v, card });
      continue;
    }
    const re = new RegExp(ins.pattern.source, ins.pattern.flags.includes('g') ? ins.pattern.flags : ins.pattern.flags + 'g');
    let m: RegExpExecArray | null;
    while ((m = re.exec(line))) {
      if (m[0].length === 0) {
        re.lastIndex++;
        continue;
      }
      const raw = m[0];
      const text = ins.trim ? ins.trim(raw) : raw;
      const from = m.index;
      const to = from + text.length;
      if (from > col) break;
      if (col <= to) {
        const card = safeInspect(ins, text, ctx);
        if (card) {
          out.push({ from, to, text, card });
          break;
        }
      }
    }
  }
  return out;
}

function safeInspect(ins: Inspector, v: string, ctx: Ctx): Card | null {
  try {
    return ins.inspect(v, ctx);
  } catch {
    return null;
  }
}

/** Every value of one kind in a text, validated; for Extract Matches. */
export function* findAll(ins: Inspector, text: string, ctx: Ctx): Generator<{ from: number; text: string }> {
  const re = new RegExp(ins.pattern.source, ins.pattern.flags.includes('g') ? ins.pattern.flags : ins.pattern.flags + 'g');
  const seen = new Map<string, boolean>();
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (m[0].length === 0) {
      re.lastIndex++;
      continue;
    }
    const v = ins.trim ? ins.trim(m[0]) : m[0];
    let ok = seen.get(v);
    if (ok === undefined) {
      ok = !!safeInspect(ins, v, ctx);
      seen.set(v, ok);
    }
    if (ok) yield { from: m.index, text: v };
  }
}
