/** The menus labels are changed from: a file's own (sidebar, tab, toolbar) and a label's, in the sidebar. */
import type { MenuEntry } from './contextMenu';
import { dialog } from './dialog.svelte';
import { LABEL_COLOURS, TINTS, canLabel, labelNamed, nextColour, type Label } from './labels';
import { labels } from './labels.svelte';
import { errorMessage, labelCreate, labelDelete, labelFiles, labelUpdate, openSettingsWindow } from './tauri';

/** Runs a change; one that fails is said. */
export async function tryLabel(change: () => Promise<unknown>): Promise<void> {
  try { await change(); } catch (e) { await dialog.alert('The labels did not change', errorMessage(e)); }
}

const editLabels = (): MenuEntry => ({ label: 'Edit Labels…', action: () => void openSettingsWindow({ section: 'labels' }) });

/** Asks for a name and gives the file that label: a new one, or the one already called so. */
async function newLabelFor(path: string): Promise<void> {
  const name = await dialog.prompt('Name of the new label:');
  if (!name?.trim()) return;
  await tryLabel(async () => {
    const id = labelNamed(labels.list, name)?.id ?? (await labelCreate(name, nextColour(labels.list), 'light'));
    await labelFiles([path], id, true);
  });
}

/** Every label with a check mark, New Label…, Edit Labels…. */
export function labelChoices(path: string): MenuEntry[] {
  const own = labels.of(path).map((l) => l.id);
  return [
    ...labels.list.map((l) => {
      const on = own.includes(l.id);
      return { label: l.name, checked: on, action: () => void tryLabel(() => labelFiles([path], l.id, !on)) };
    }),
    'separator',
    { label: 'New Label…', action: () => void newLabelFor(path) },
    editLabels(),
  ];
}

/** "Labels ▸" of a file's menu; nothing where a document is not a file. */
export const labelsEntry = (path: string): MenuEntry[] => (canLabel(path) ? [{ label: 'Labels', submenu: labelChoices(path) }] : []);

export async function askDelete(l: Label): Promise<void> {
  const n = labels.counts.get(l.id) ?? 0;
  const has = n === 0 ? 'No file has it.' : `${n === 1 ? 'One file has' : `${n.toLocaleString()} files have`} it. The ${n === 1 ? 'file is' : 'files are'} not touched.`;
  if (await dialog.confirm(`Delete the label “${l.name}”?`, { okLabel: 'Delete', danger: true, detail: has })) {
    await tryLabel(() => labelDelete(l.id));
  }
}

/** A label's own menu, in the sidebar. */
export function labelEntries(l: Label): MenuEntry[] {
  const on = labels.filter.includes(l.id);
  const same = (hex: string) => hex.toLowerCase() === l.colour.toLowerCase();
  return [
    { label: on ? 'Show All Files' : 'Show Its Files', action: () => { labels.filter = on ? [] : [l.id]; } },
    'separator',
    {
      label: 'Rename…',
      action: async () => {
        const name = await dialog.prompt('Rename the label to:', l.name);
        if (name?.trim() && name !== l.name) await tryLabel(() => labelUpdate(l.id, { name }));
      },
    },
    {
      label: 'Colour',
      submenu: [
        ...LABEL_COLOURS.map((c) => ({ label: c.name, checked: same(c.hex), action: () => void tryLabel(() => labelUpdate(l.id, { colour: c.hex })) })),
        'separator',
        { label: 'Other…', action: () => void openSettingsWindow({ section: 'labels' }) },
      ],
    },
    {
      label: 'Tint',
      submenu: TINTS.map((t) => ({ label: t.label, checked: t.value === l.tint, action: () => void tryLabel(() => labelUpdate(l.id, { tint: t.value })) })),
    },
    { label: 'Delete…', action: () => void askDelete(l) },
    'separator',
    editLabels(),
  ];
}
