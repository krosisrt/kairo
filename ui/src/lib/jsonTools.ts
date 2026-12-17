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
