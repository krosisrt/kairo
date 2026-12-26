/**
 * The user's own colour schemes (theme-kit DESIGN T4, TK5): the files of the
 * schemes folder, read as theme-kit schemes. Both windows keep this list: the
 * notes are painted from it, and the settings choose from it.
 */

import { type Scheme, BUILTIN_SCHEMES, readScheme } from '@krosis/theme-kit';
import { onSchemesChanged, schemesList } from './tauri';

export interface CustomSchemes {
  /** The schemes that read well, by id (the file name). */
  byId: Record<string, Scheme>;
  /** Files that are not schemes: the id and why. */
  problems: Record<string, string>;
}

/**
 * Scheme files as schemes. A file named as a built-in is left out (a custom
 * id never shadows a built-in), as is one that is not a scheme: both are
 * listed in `problems`.
 */
export function readCustomSchemes(files: readonly { id: string; text: string }[]): CustomSchemes {
  const out: CustomSchemes = { byId: {}, problems: {} };
  for (const f of files) {
    if (Object.hasOwn(BUILTIN_SCHEMES, f.id)) {
      out.problems[f.id] = 'has the name of a built-in scheme';
      continue;
    }
    try {
      out.byId[f.id] = readScheme(f.text, f.id).scheme;
    } catch (e) {
      out.problems[f.id] = e instanceof Error ? e.message : String(e);
    }
  }
  return out;
}

export const customSchemes = $state<CustomSchemes>({ byId: {}, problems: {} });

/** The custom schemes in the shape the pickers take (theme-kit `schemeGroups`, `SchemeSelect`). */
export function customList(): Pick<Scheme, 'id' | 'name' | 'appearance'>[] {
  return Object.values(customSchemes.byId).map(({ id, name, appearance }) => ({ id, name, appearance }));
}

/** Read the schemes folder again. A failure leaves the list as it was. */
export async function loadCustomSchemes(): Promise<void> {
  try {
    const next = readCustomSchemes(await schemesList());
    customSchemes.byId = next.byId;
    customSchemes.problems = next.problems;
  } catch (e) {
    console.error("Couldn't read the schemes folder:", e);
  }
}

/** Reads the folder now and again on every `schemes-changed`; returns what stops it. */
export async function watchCustomSchemes(): Promise<() => void> {
  void loadCustomSchemes();
  try {
    return await onSchemesChanged(() => void loadCustomSchemes());
  } catch {
    return () => {}; // outside Tauri
  }
}
