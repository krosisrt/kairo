/**
 * Replace across files, shared by the Find & Replace view and Rename Symbol:
 * the backend writes files on disk (keeping their originals in the journal);
 * open documents get their new text here, in their tabs. Undo puts both
 * back, each only if it is still as the replace left it.
 */
import {
  replaceApply, replaceUndo, applyLineEdits, recipeApply, type LineEdit, type ReplaceArgs, type ReplaceResult, type RecipeArgs,
} from './tauri';
import { documents } from './documents.svelte';

export interface AppliedReplace {
  result: ReplaceResult;
  /** The journal batch for the files written on disk. */
  journal: string | null;
  /** Open documents changed in their tabs: their text before and after. */
  buffers: { path: string; before: string; after: string }[];
  replaced: number;
  files: number;
}

/** The window's open, editable documents, as their text is now. */
export function openBuffers(): { path: string; text: string }[] {
  documents.settleTyped();
  return Object.values(documents.docs)
    .filter((d) => d.status === 'ready' && !d.readOnly)
    .map((d) => ({ path: d.path, text: d.text }));
}

export function applyReplace(args: ReplaceArgs): Promise<AppliedReplace> {
  return applyWith(args.buffers, () => replaceApply(args));
}

/** Run a replace recipe (see `recipe_apply`). */
export function applyRecipe(args: RecipeArgs): Promise<AppliedReplace> {
  return applyWith(args.buffers, () => recipeApply(args));
}

/** Write lines edited in the results back (see `apply_line_edits`). */
export function applyEdits(edits: LineEdit[]): Promise<AppliedReplace> {
  const buffers = openBuffers();
  return applyWith(buffers, () => applyLineEdits(edits, buffers));
}

async function applyWith(sentBuffers: { path: string; text: string }[], run: () => Promise<ReplaceResult>): Promise<AppliedReplace> {
  const sent = new Map(sentBuffers.map((b) => [b.path, b.text]));
  const result = await run();
  documents.settleTyped();
  const buffers: AppliedReplace['buffers'] = [];
  for (const f of result.files) {
    if (f.outcome !== 'buffer' || f.text === null) continue;
    const doc = documents.docs[f.path];
    const before = sent.get(f.path);
    // Edited while the replace ran: leave it.
    if (!doc || before === undefined || doc.text !== before) continue;
    documents.setText(f.path, f.text);
    buffers.push({ path: f.path, before, after: f.text });
  }
  const files = result.files.filter((f) => f.outcome === 'write' || f.outcome === 'buffer').length;
  return { result, journal: result.journal, buffers, replaced: result.replaced, files };
}

/** Put back what a replace changed, where it is still as the replace left it. */
export async function undoReplace(a: Pick<AppliedReplace, 'journal' | 'buffers'>): Promise<{ restored: number; skipped: number }> {
  let restored = 0;
  let skipped = 0;
  documents.settleTyped();
  if (a.journal) {
    const r = await replaceUndo(a.journal);
    restored += r.restored;
    skipped += r.files.length - r.restored;
  }
  for (const b of a.buffers) {
    const doc = documents.docs[b.path];
    if (doc && doc.text === b.after) {
      documents.setText(b.path, b.before);
      restored++;
    } else {
      skipped++;
    }
  }
  return { restored, skipped };
}

const count = (n: number, one: string, many: string) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** What a plan will do, in sentences for the confirmation. */
export function describePlan(plan: ReplaceResult, name: (path: string) => string): string[] {
  const of = (o: string) => plan.files.filter((f) => f.outcome === o);
  const sum = (fs: { count: number }[]) => fs.reduce((n, f) => n + f.count, 0);
  const writes = of('write');
  const tabs = of('buffer');
  const skips = of('skip');
  const left = of('excluded');
  const lines: string[] = [];
  if (writes.length) {
    lines.push(`Written to disk: ${count(sum(writes), 'match', 'matches')} in ${count(writes.length, 'file', 'files')}. A copy of each file is kept, so this can be undone.`);
  }
  if (tabs.length) {
    const names = tabs.map((f) => name(f.path)).slice(0, 4).join(', ') + (tabs.length > 4 ? '…' : '');
    lines.push(`Changed in open tabs, not saved: ${count(sum(tabs), 'match', 'matches')} in ${names}. Review them, then save.`);
  }
  if (skips.length) {
    const shown = skips.slice(0, 5).map((f) => `  ${name(f.path)}: ${f.reason ?? 'skipped'}`);
    const more = skips.length > 5 ? `\n  and ${skips.length - 5} more` : '';
    lines.push(`Skipped: ${count(skips.length, 'file', 'files')}\n${shown.join('\n')}${more}`);
  }
  if (left.length) lines.push(`Left out by you: ${count(left.length, 'file', 'files')}.`);
  return lines;
}

/** Files the plan changes (on disk or in tabs). */
export function changedFiles(plan: ReplaceResult): number {
  return plan.files.filter((f) => f.outcome === 'write' || f.outcome === 'buffer').length;
}
