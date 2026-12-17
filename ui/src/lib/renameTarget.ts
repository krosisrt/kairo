/**
 * Where renaming `path` to `name` puts it: the same folder. Null when there is
 * nothing to do; throws on a name that isn't one (a `/` would move the file).
 */
export function renameTarget(path: string, name: string | null): string | null {
  const cut = path.lastIndexOf('/') + 1;
  if (!name || !name.trim() || name === path.slice(cut)) return null;
  if (name.includes('/') || name === '.' || name === '..') {
    throw new Error(`“${name}” can’t be a file name`);
  }
  return path.slice(0, cut) + name;
}
