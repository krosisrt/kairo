/**
 * JSON validation + formatting helpers.
 *
 * `JSON.parse` errors are engine-specific and on WKWebView (the macOS Tauri
 * webview) carry no position, so `validateJson` hand-rolls a scanner that
 * reports the first structural error as a 1-based line/column.
 */

export interface JsonError {
  line: number; // 1-based
  col: number;  // 1-based
  message: string;
}

/** Returns null when `text` is valid JSON, else the first error's location. */
export function validateJson(text: string): JsonError | null {
  try {
    JSON.parse(text);
    return null;
  } catch {
    return locateError(text);
  }
}

function locateError(text: string): JsonError {
  const n = text.length;
  let i = 0;

  const at = (idx: number): { line: number; col: number } => {
    let line = 1, col = 1;
    for (let k = 0; k < idx && k < n; k++) {
      if (text[k] === '\n') { line++; col = 1; } else col++;
    }
    return { line, col };
  };
  const err = (message: string, idx = i): JsonError => ({ ...at(idx), message });

  const ws = () => { while (i < n && ' \t\n\r'.includes(text[i])) i++; };
  const isDigit = (c: string) => c >= '0' && c <= '9';

  function value(): JsonError | null {
    ws();
    if (i >= n) return err('Unexpected end of input');
    const c = text[i];
    if (c === '{') return object();
    if (c === '[') return array();
    if (c === '"') return string();
    if (c === '-' || isDigit(c)) return number();
    if (text.startsWith('true', i)) { i += 4; return null; }
    if (text.startsWith('false', i)) { i += 5; return null; }
    if (text.startsWith('null', i)) { i += 4; return null; }
    return err(`Unexpected token ${JSON.stringify(c)}`);
  }

  function string(): JsonError | null {
    i++; // opening quote
    while (i < n) {
      const c = text[i++];
      if (c === '"') return null;
      if (c === '\n') return err('Unterminated string', i - 1);
      if (c === '\\') {
        if (i >= n) return err('Unterminated escape');
        const e = text[i++];
        if (e === 'u') {
          for (let k = 0; k < 4; k++) {
            const h = text[i++];
            if (!h || !/[0-9a-fA-F]/.test(h)) return err('Invalid \\u escape', i - 1);
          }
        } else if (!'"\\/bfnrt'.includes(e)) {
          return err(`Invalid escape "\\${e}"`, i - 2);
        }
      }
    }
    return err('Unterminated string');
  }

  function number(): JsonError | null {
    const start = i;
    if (text[i] === '-') i++;
    if (text[i] === '0') i++;
    else if (text[i] >= '1' && text[i] <= '9') { while (isDigit(text[i])) i++; }
    else return err('Invalid number', start);
    if (text[i] === '.') { i++; if (!isDigit(text[i])) return err('Invalid number', i); while (isDigit(text[i])) i++; }
    if (text[i] === 'e' || text[i] === 'E') {
      i++;
      if (text[i] === '+' || text[i] === '-') i++;
      if (!isDigit(text[i])) return err('Invalid exponent', i);
      while (isDigit(text[i])) i++;
    }
    return null;
  }

  function object(): JsonError | null {
    i++; // {
    ws();
    if (text[i] === '}') { i++; return null; }
    for (;;) {
      ws();
      if (text[i] !== '"') return err('Expected a property name (string)');
      const e1 = string(); if (e1) return e1;
      ws();
      if (text[i] !== ':') return err("Expected ':' after property name");
      i++;
      const ev = value(); if (ev) return ev;
      ws();
      if (text[i] === ',') { i++; continue; }
      if (text[i] === '}') { i++; return null; }
      return err("Expected ',' or '}'");
    }
  }

  function array(): JsonError | null {
    i++; // [
    ws();
    if (text[i] === ']') { i++; return null; }
    for (;;) {
      const ev = value(); if (ev) return ev;
      ws();
      if (text[i] === ',') { i++; continue; }
      if (text[i] === ']') { i++; return null; }
      return err("Expected ',' or ']'");
    }
  }

  const e = value();
  if (e) return e;
  ws();
  if (i < n) return err('Unexpected trailing content');
  return err('Invalid JSON');
}

/** True when the JSON text is on a single line (minified). */
export function isMinifiedJson(text: string): boolean {
  return !text.trim().includes('\n');
}

/** Where the string that starts at `from` (its opening quote) ends: after its closing quote. */
function stringEnd(text: string, from: number): number {
  let i = from + 1;
  while (text[i] !== '"') i += text[i] === '\\' ? 2 : 1;
  return i + 1;
}

/** The next token of valid JSON from `i` on: a string, a number or word, or one of `{}[],:`. */
function tokenAt(text: string, i: number): { at: number; end: number } | null {
  while (i < text.length && ' \t\n\r'.includes(text[i])) i++;
  if (i >= text.length) return null;
  if (text[i] === '"') return { at: i, end: stringEnd(text, i) };
  if ('{}[],:'.includes(text[i])) return { at: i, end: i + 1 };
  let end = i + 1;
  while (end < text.length && !' \t\n\r{}[],:"'.includes(text[end])) end++;
  return { at: i, end };
}

/**
 * Valid JSON with other spaces between its tokens: `indent` spaces a level, or
 * all on one line when it is 0. The tokens stay as they are written.
 * JSON.parse and JSON.stringify would change them: a long number loses its last
 * digits, 1.0 becomes 1, and of two equal keys only the last is kept.
 */
export function respaceJson(text: string, indent: number): string {
  const out: string[] = [];
  let depth = 0;
  const line = () => { if (indent) out.push('\n', ' '.repeat(indent * depth)); };
  let before = '';
  for (let t = tokenAt(text, 0); t; t = tokenAt(text, t.end)) {
    const token = text.slice(t.at, t.end);
    const closes = token === '}' || token === ']';
    if (closes) depth--;
    // A new line after an opening bracket (unless it closes at once) and before a closing one.
    if (before === '{' || before === '[' ? !closes : closes) line();
    out.push(token);
    if (token === '{' || token === '[') depth++;
    else if (token === ',') line();
    else if (token === ':' && indent) out.push(' ');
    before = token;
  }
  return out.join('');
}

/**
 * Valid JSON on one line with the keys of every object in order, each value as
 * it is written. Equal keys are all kept, in the order they had.
 */
export function sortJsonKeys(text: string): string {
  interface Open { object: boolean; members: { key: string; text: string }[]; key: string; raw: string }
  const open: Open[] = [];
  let whole = '';
  const add = (value: string) => {
    const o = open[open.length - 1];
    if (!o) whole = value;
    else if (!o.object) o.members.push({ key: '', text: value });
    else if (!o.raw) { o.raw = value; o.key = JSON.parse(value) as string; }
    else { o.members.push({ key: o.key, text: `${o.raw}:${value}` }); o.raw = ''; }
  };
  for (let t = tokenAt(text, 0); t; t = tokenAt(text, t.end)) {
    const token = text.slice(t.at, t.end);
    if (token === '{' || token === '[') open.push({ object: token === '{', members: [], key: '', raw: '' });
    else if (token === '}' || token === ']') {
      const o = open.pop()!;
      if (o.object) o.members.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
      const inside = o.members.map((m) => m.text).join(',');
      add(o.object ? `{${inside}}` : `[${inside}]`);
    } else if (token !== ',' && token !== ':') add(token);
  }
  return whole;
}
