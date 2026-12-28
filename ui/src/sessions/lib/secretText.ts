/**
 * Whether a text may hold a password, a token or a key: Kairo then does not write it to a file by
 * itself. The same rule as the query history's, and tested with the same examples:
 * skein/src/db/secrets.rs, which says what each part is for. Change both.
 */
import { askAt } from './askText';

const NAME = '(?:tokens?|secrets?|credentials?|(?:api|access|private|secret|auth|client|encryption|signing)[ _-]?keys?)';
const re = (pattern: string, flags = '') => new RegExp(pattern.replaceAll('NAME', NAME), flags);
const r = String.raw;

const WORD = /password|passwd|pwd|passphrase/i;
const SHAPE = re(
  r`\b(?:gh[pousr]_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|glpat-[A-Za-z0-9_-]{20}|xox[abeprs]-[A-Za-z0-9-]{10}|(?:AKIA|ASIA)[A-Z0-9]{16}` +
    r`|AIza[A-Za-z0-9_-]{30}|sk-[A-Za-z0-9_-]{20}|hv[sbr]\.[A-Za-z0-9_-]{20}|[Bb][Ee][Aa][Rr][Ee][Rr]\s+[A-Za-z0-9_.~+/=-]{16})` +
    r`|-----BEGIN [A-Z ]{0,30}PRIVATE KEY`,
);
/** A signed token, `eyJ….eyJ…`: each run of its characters is read once, as Rust's patterns do by themselves. */
function hasJwt(text: string): boolean {
  if (!text.includes('.eyJ')) return false;
  for (const m of text.matchAll(/[A-Za-z0-9_-]+(?=(\.eyJ[A-Za-z0-9_-]{8})?)/g)) if (m[1] && /\beyJ[A-Za-z0-9_-]{8}/.test(m[0])) return true;
  return false;
}
const ASSIGNED = re(
  r`NAME["'\x60\]]?\s{0,20}(?:\)\s{0,20}){0,3}(?:::\s{0,5}[a-z_]{1,30}\s{0,20})?` +
    r`(?:(?:=>|:=|<>|!=|!?~\*?|=|:|\b(?:to|(?:not\s{1,20})?(?:in|i?like|similar\s{1,20}to))\b)\s{0,20}\(?\s{0,20}(?:(?:e|n|b|x|u&)?'[^']|\$[a-z0-9_]{0,60}\$[^$])|:\s{0,20}"[^"])` +
    r`|\bset_config\s{0,20}\(\s{0,20}'[^']{0,200}NAME'\s{0,20},\s{0,20}'[^']`,
  'i',
);
const INSERT = re(r`\binsert\s{1,20}(?:or\s{1,20}[a-z]{1,20}\s{1,20})?into\s{1,20}[^()';]{1,300}\(([^()]{1,8000})\)`, 'i');
const COLUMN = re(r`NAME["\x60\]]?\s*$`, 'i');
const NAMED = re(r`NAME(?:[^a-z0-9_]|$)`, 'i');
const LONG = /[A-Za-z0-9+/_=-]{20,}/g;
const ID = /^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}|[0-9a-f]+|[0-9A-F]+)$/;

export function mayHoldSecret(text: string): boolean {
  let named = false;
  // ``{{ask:Label:`default`}}``: its default is a value like a quoted one.
  let sql = '';
  let done = 0;
  const seen = {};
  for (let at = 0; (at = text.indexOf('{{ask:', at)) >= 0; ) {
    const ask = askAt(text, at, seen);
    if (!ask) {
      at++;
      continue;
    }
    named ||= !!ask.fallback && NAMED.test(ask.label);
    sql += `${text.slice(done, at)}'${ask.fallback.replaceAll("'", "''")}'`;
    at = done = ask.to;
  }
  sql += text.slice(done);
  return named || WORD.test(text) || text.split('://').slice(1).some(loginInAddress) || SHAPE.test(text) || hasJwt(text) || ASSIGNED.test(sql) || valuesGiveAway(sql, 3);
}

function loginInAddress(rest: string): boolean {
  const address = /^[^\s'"]*/.exec(rest)![0];
  return address.slice(0, Math.max(0, address.lastIndexOf('@'))).includes(':');
}

/** `deep`: how far to look into SQL inside a quoted value. */
function valuesGiveAway(sql: string, deep: number): boolean {
  return statements(sql).some(({ text, values }) => {
    if (!values.length) return false;
    const named = NAMED.test(text);
    const column = INSERT.exec(text)?.[1].split(',').some((c) => COLUMN.test(c));
    return values.some((v) => {
      const words = /\s/.test(v);
      if (words && v.includes("'")) return deep > 0 && valuesGiveAway(v, deep - 1);
      return (!words && column && v.length >= 8 && /\d/.test(v) && !/^\d{4}-\d\d-\d\d/.test(v)) || (v.match(LONG) ?? []).some((s) => random(s, named && !words));
    });
  });
}

/** Letters and digits in no order. An id or a checksum counts only beside a name that says secret. */
function random(s: string, named: boolean): boolean {
  if (!/\d/.test(s) || !/[A-Za-z]/.test(s)) return false;
  if (ID.test(s)) return named;
  const kind = (c: string) => (/\d/.test(c) ? 1 : /[A-Z]/.test(c) ? 2 : /[a-z]/.test(c) ? 3 : 0);
  let turns = 0;
  for (let i = 1, a = kind(s[0]); i < s.length; i++) {
    const b = kind(s[i]);
    if (a && b && a !== b && !(a === 2 && b === 3)) turns++;
    a = b;
  }
  return turns >= 5;
}

/** Each statement and the quoted values in it; comments hold none. */
function statements(sql: string): { text: string; values: string[] }[] {
  const out: { text: string; values: string[] }[] = [];
  // A comment, a quoted name, a value (in `E'…'` a backslash takes the next character), a `$tag$ … $tag$`, or
  // a statement's end. What is never closed runs to the end.
  const token = /--[^\n]*|\/\*[^]*?(?:\*\/|$)|"[^"]*(?:"|$)|(?:[eE]'([^'\\]*(?:(?:\\[^]|'')[^'\\]*)*)|'([^']*(?:''[^']*)*))(?:'|\\?$)|\$((?:[A-Za-z_]\w*)?)\$|[\w$]+|;/g;
  let start = 0;
  let values: string[] = [];
  for (let m; (m = token.exec(sql)); ) {
    const value = m[1] ?? m[2];
    if (value !== undefined) values.push(value);
    else if (m[3] !== undefined) {
      const from = token.lastIndex;
      const end = sql.indexOf(m[0], from);
      values.push(sql.slice(from, end < 0 ? sql.length : end));
      token.lastIndex = end < 0 ? sql.length : end + m[0].length;
    } else if (m[0] === ';') {
      out.push({ text: sql.slice(start, m.index), values });
      [start, values] = [m.index + 1, []];
    }
  }
  out.push({ text: sql.slice(start), values });
  return out;
}
