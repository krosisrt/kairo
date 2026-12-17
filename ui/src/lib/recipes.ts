/**
 * Replace recipes as the user writes them: one step per line,
 *
 *     find,replace,flags
 *
 * in CSV (quote a field that holds a comma: "a, b"; double a quote inside
 * quotes: ""), or tab-separated. Flags: r = regex, c = match case, w = whole
 * word. Blank lines and lines starting with # are skipped, and so is a first
 * line reading `find,replace…` (a CSV header). Saved per window.
 */

export interface RecipeStep {
  find: string;
  replace: string;
  regex: boolean;
  matchCase: boolean;
  wholeWord: boolean;
}

export interface Recipe {
  name: string;
  /** The steps as written. */
  text: string;
}

/** One CSV (or tab-separated) line's fields. */
export function splitFields(line: string): string[] {
  if (line.includes('\t') && !line.includes(',')) return line.split('\t');
  const out: string[] = [];
  let cur = '';
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quoted) {
      if (c === '"' && line[i + 1] === '"') { cur += '"'; i++; }
      else if (c === '"') quoted = false;
      else cur += c;
    } else if (c === '"' && cur === '') {
      quoted = true;
    } else if (c === ',') {
      out.push(cur);
      cur = '';
    } else {
      cur += c;
    }
  }
  out.push(cur);
  return out;
}

export function parseRecipe(text: string): { steps: RecipeStep[]; errors: string[] } {
  const steps: RecipeStep[] = [];
  const errors: string[] = [];
  let first = true;
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trimEnd();
    if (!line.trim() || line.trimStart().startsWith('#')) return;
    const f = splitFields(line);
    if (first && f[0].trim().toLowerCase() === 'find' && (f[1] ?? '').trim().toLowerCase().startsWith('replace')) {
      first = false;
      return;
    }
    first = false;
    if (f.length < 2) {
      errors.push(`Line ${i + 1}: write it as find,replace (or find,replace,flags)`);
      return;
    }
    if (!f[0]) {
      errors.push(`Line ${i + 1}: nothing to find`);
      return;
    }
    const flags = (f[2] ?? '').toLowerCase();
    const unknown = flags.replace(/[rcw\s]/g, '');
    if (unknown) errors.push(`Line ${i + 1}: unknown flag “${unknown}” (r regex, c match case, w whole word)`);
    steps.push({
      find: f[0],
      replace: f[1],
      regex: flags.includes('r'),
      matchCase: flags.includes('c'),
      wholeWord: flags.includes('w'),
    });
  });
  return { steps, errors };
}

const KEY = 'kairo-recipes';

export function loadRecipes(): Recipe[] {
  try {
    const raw = localStorage.getItem(KEY);
    const v: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(v)
      ? v.filter((r): r is Recipe => typeof r?.name === 'string' && typeof r?.text === 'string')
      : [];
  } catch {
    return [];
  }
}

export function saveRecipes(list: Recipe[]): void {
  try { localStorage.setItem(KEY, JSON.stringify(list)); } catch { /* not essential */ }
}
