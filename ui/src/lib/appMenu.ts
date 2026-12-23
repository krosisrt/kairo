/**
 * The menu behind the header's button on Linux, and its keys (theme-kit STYLE.md, "The menu on
 * Linux"; OCU-65). macOS has the same items in its menu bar (src-tauri/src/menu.rs), which also
 * runs their keys; on Linux there is no native menu, so `linuxShortcut` does.
 *
 * Labels come from `COMMANDS`, so the menu, the ⌘K list and the menu bar say the same.
 */
import type { MenuEntry, MenuGroup, MenuLine } from '@krosis/theme-kit';
import { COMMANDS } from './commands';

/** Items of the menu that are not in the ⌘K list. */
const OWN: Record<string, string> = {
  newWindow: 'New Window',
  closeTab: 'Close Tab',
  closeWindow: 'Close Window',
  quit: 'Quit',
  undo: 'Undo',
  redo: 'Redo',
  cut: 'Cut',
  copy: 'Copy',
  paste: 'Paste',
  selectAll: 'Select All',
  tools: 'Tools…',
  fullscreen: 'Full Screen',
  minimise: 'Minimise',
  maximise: 'Maximise',
  about: 'About Kairo',
};

const LAYOUT: [string, (string | MenuLine)[]][] = [
  ['File', ['newWindow', 'newDocument', 'addFolder', 'line', 'settings', 'line', 'closeTab', 'reopenClosed', 'closeWindow', 'line', 'quit']],
  ['Edit', ['undo', 'redo', 'line', 'cut', 'copy', 'paste', 'selectAll', 'line', 'find', 'findReplace', 'findInFiles', 'replaceHistory']],
  ['View', ['toggleSidebar', 'showHidden', 'refresh', 'line', 'split', 'splitDown', 'closeColumn', 'line', 'fullscreen']],
  ['Go', ['back', 'forward', 'line', 'definition', 'references', 'rename', 'line', 'symbolsInFile', 'symbolsInWorkspace', 'line', 'goToLine', 'bracket']],
  ['Tools', ['inspect', 'tools', 'line', 'generate', 'insertUuid', 'insertNow', 'line', 'toggleInvisibles', 'regexChecker', 'line', 'runInTerminal', 'runInSkein']],
  ['Window', ['minimise', 'maximise']],
  ['Help', ['about']],
];

/** The keys of each item on Linux, as shown and as matched. `editor`: only with the focus in a
 *  document's text (elsewhere the key means something else, or nothing). `page`: shown here, run
 *  where it always was (the editor, MainPanel, App), which takes Ctrl already. */
interface LinuxKey {
  id: string;
  keys: string;
  editor?: boolean;
  page?: boolean;
}
export const LINUX_KEYS: LinuxKey[] = [
  { id: 'newWindow', keys: 'Ctrl+Shift+N' },
  { id: 'newDocument', keys: 'Ctrl+N' },
  { id: 'settings', keys: 'Ctrl+,' },
  { id: 'closeTab', keys: 'Ctrl+W' },
  { id: 'reopenClosed', keys: 'Ctrl+Shift+T' },
  { id: 'quit', keys: 'Ctrl+Q' },
  { id: 'undo', keys: 'Ctrl+Z', page: true },
  { id: 'redo', keys: 'Ctrl+Shift+Z', page: true },
  { id: 'cut', keys: 'Ctrl+X', page: true },
  { id: 'copy', keys: 'Ctrl+C', page: true },
  { id: 'paste', keys: 'Ctrl+V', page: true },
  { id: 'selectAll', keys: 'Ctrl+A', page: true },
  { id: 'find', keys: 'Ctrl+F', page: true },
  { id: 'findReplace', keys: 'Ctrl+Alt+F', page: true },
  { id: 'findInFiles', keys: 'Ctrl+Shift+F', page: true },
  { id: 'toggleSidebar', keys: 'Ctrl+B' },
  { id: 'showHidden', keys: 'Ctrl+Shift+.' },
  { id: 'refresh', keys: 'Ctrl+R' },
  // In a document's text Ctrl+Shift+\\ is Go to Bracket (first match wins).
  { id: 'bracket', keys: 'Ctrl+Shift+\\', editor: true },
  { id: 'split', keys: 'Ctrl+\\' },
  { id: 'splitDown', keys: 'Ctrl+Shift+\\' },
  { id: 'fullscreen', keys: 'F11' },
  { id: 'back', keys: 'Ctrl+-' },
  { id: 'forward', keys: 'Ctrl+Shift+-' },
  { id: 'definition', keys: 'F12' },
  { id: 'references', keys: 'Shift+F12' },
  { id: 'rename', keys: 'F2' },
  { id: 'symbolsInFile', keys: 'Ctrl+Shift+O' },
  { id: 'symbolsInWorkspace', keys: 'Ctrl+T' },
  { id: 'goToLine', keys: 'Ctrl+G' },
  { id: 'inspect', keys: 'Ctrl+I', page: true },
  { id: 'tools', keys: 'Ctrl+Shift+P', page: true },
  { id: 'runInTerminal', keys: 'Ctrl+Enter', editor: true },
];

/** The key's place on the keyboard: Shift and the layout change what it types, not where it is. */
const CODES: Record<string, string> = { ',': 'Comma', '.': 'Period', '-': 'Minus', '\\': 'Backslash' };
const codeOf = (key: string) => CODES[key] ?? (/^[A-Z]$/.test(key) ? `Key${key}` : key);

type Keys = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>;

/** The menu item a key press runs on Linux, or null: not a shortcut, or one the page runs. */
export function linuxShortcut(e: Keys, inEditor: boolean): string | null {
  if (e.metaKey) return null;
  for (const k of LINUX_KEYS) {
    if (k.page || (k.editor && !inEditor)) continue;
    const parts = k.keys.split('+');
    if (codeOf(parts[parts.length - 1]) !== e.code) continue;
    if (parts.includes('Ctrl') === e.ctrlKey && parts.includes('Shift') === e.shiftKey && parts.includes('Alt') === e.altKey) return k.id;
  }
  return null;
}

/** The pane Ctrl+1–4 goes to (0 to 3), or null. */
export function paneShortcut(e: Keys): number | null {
  const m = /^Digit([1-4])$/.exec(e.code);
  return m && e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey ? Number(m[1]) - 1 : null;
}

export interface MenuState {
  /** A document's text has an editor to act on. */
  editor: boolean;
  showHidden: boolean;
}

export function appMenu(state: MenuState, run: (id: string) => void): MenuGroup[] {
  const entry = (id: string): MenuEntry => {
    const c = COMMANDS.find((x) => x.id === id);
    const label = OWN[id] ?? c?.label;
    if (!label) throw new Error(`appMenu: no label for ${id}`);
    return {
      id,
      label,
      keys: LINUX_KEYS.find((k) => k.id === id)?.keys,
      // Find works without a document too: it goes to the header's search field.
      disabled: !!c?.editor && !state.editor && id !== 'findReplace',
      checked: id === 'showHidden' ? state.showHidden : undefined,
      run: () => run(id),
    };
  };
  return LAYOUT.map(([label, ids]) => ({
    id: label.toLowerCase(),
    label,
    entries: ids.map((id) => (id === 'line' ? 'line' : entry(id))),
  }));
}
