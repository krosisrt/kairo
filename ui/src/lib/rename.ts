/**
 * Rename Symbol (F2): a name, everywhere it is used as code — the places Find
 * All References finds — and nowhere else (not in comments or strings, not in
 * files of another language family). It runs as a Replace All over those
 * places, so it gets the same checks, confirmation, journal and undo.
 */
import { renamePrepare, replacePlan } from './tauri';
import { unindexedType } from './codeNav.svelte';
import { dialog } from './dialog.svelte';
import { applyReplace, undoReplace, openBuffers, describePlan, changedFiles } from './replaceRun';

/** A name in the languages Kairo parses: letters, digits, `_`, `$`; not starting with a digit. */
const NAME = /^[\p{L}_$][\p{L}\p{N}_$]*$/u;

const fileName = (p: string) => p.split('/').pop() ?? p;
const count = (n: number, one: string, many: string) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** Ask for the new name, show what will change, rename, and offer Undo. */
export async function renameSymbol(name: string, path: string, text: string): Promise<void> {
  const next = (await dialog.prompt(`Rename “${name}” to:`, name))?.trim();
  if (!next || next === name) return;
  if (!NAME.test(next)) {
    await dialog.alert(`“${next}” isn't a name`, 'Use letters, digits and _ (not starting with a digit).');
    return;
  }
  let prepared: Awaited<ReturnType<typeof renamePrepare>>;
  try {
    prepared = await renamePrepare(name, path, text);
  } catch (e) {
    await dialog.alert(`Can't rename “${name}”`, String(e));
    return;
  }
  const args = {
    job: prepared.job,
    replacement: next,
    preserveCase: false,
    excludedFiles: [],
    excludedHits: [],
    buffers: openBuffers(),
  };
  const plan = await replacePlan(args);
  const lines = describePlan(plan, fileName);
  if (!plan.replaced) {
    await dialog.alert(`Nothing to rename`, lines.join('\n\n') || undefined);
    return;
  }
  // Of a type that isn't indexed, no other file is known: say so, or the name stays in them unseen.
  const alone = await unindexedType(path);
  const go = await dialog.choose(
    `Rename “${name}” to “${next}” in ${count(plan.replaced, 'place', 'places')}, ${count(changedFiles(plan), 'file', 'files')}?`,
    [
      { label: 'Cancel', value: 'cancel', cancel: true },
      { label: 'Rename', value: 'rename', primary: true },
    ],
    `Only where “${name}” is code: not in comments or strings.${alone ? ` And only in this file: ${alone} aren't indexed (Settings › Paths & files).` : ''}\n\n${lines.join('\n\n')}`,
  );
  if (go !== 'rename') return;
  const done = await applyReplace(args);
  const late = done.result.files.filter((f) => f.outcome === 'skip').length - plan.files.filter((f) => f.outcome === 'skip').length;
  const after = await dialog.choose(
    `Renamed “${name}” to “${next}” in ${count(done.replaced, 'place', 'places')}, ${count(done.files, 'file', 'files')}`,
    [
      { label: 'Undo', value: 'undo' },
      { label: 'OK', value: 'ok', primary: true, cancel: true },
    ],
    (late > 0 ? `${count(late, 'file', 'files')} changed meanwhile and were skipped.\n\n` : '')
      + 'Open tabs that changed are not saved yet. Files on disk can also be put back later from Edit › Replace History.',
  );
  if (after !== 'undo') return;
  const r = await undoReplace(done);
  await dialog.alert(
    `Undone: ${count(r.restored, 'file', 'files')} back as they were`,
    r.skipped ? `${count(r.skipped, 'file', 'files')} edited since, left as they are.` : undefined,
  );
}
