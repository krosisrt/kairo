/**
 * The menu behind the header's button on Linux (theme-kit STYLE.md, "The menu on
 * Linux"; OCU-65). macOS has the same items in its menu bar (src-tauri/src/menu.rs), which also
 * runs their keys; on Linux there is no native menu, so `linuxShortcut` does.
 *
 * Labels come from `COMMANDS`, so the menu, the ⌘K list and the menu bar say the same.
 */
import type { MenuEntry, MenuGroup, MenuLine } from '@krosis/theme-kit';
import { COMMANDS } from './commands';
import { keysOf, shortcut, type Place } from './shortcuts';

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
  ['File', ['newWindow', 'newDocument', 'newTerminal', 'addFolder', 'line', 'settings', 'line', 'closeTab', 'reopenClosed', 'closeWindow', 'line', 'quit']],
  ['Edit', ['undo', 'redo', 'line', 'cut', 'copy', 'paste', 'selectAll', 'line', 'find', 'findReplace', 'findInFiles', 'replaceHistory']],
  ['View', ['toggleSidebar', 'showHidden', 'refresh', 'indexUsage', 'line', 'split', 'splitDown', 'closeColumn', 'line', 'fullscreen']],
  ['Go', ['back', 'forward', 'line', 'definition', 'references', 'rename', 'line', 'symbolsInFile', 'symbolsInWorkspace', 'line', 'goToLine', 'bracket']],
  ['Session', ['quickConnect', 'newHost', 'syncHosts', 'line', 'debugConnect', 'newTunnel', 'splitWith', 'line', 'hostFiles', 'macroList', 'macroBar', 'broadcast', 'line', 'sessionLogs']],
  ['Tools', ['inspect', 'tools', 'line', 'generate', 'insertUuid', 'insertNow', 'line', 'toggleInvisibles', 'regexChecker', 'line', 'runInTerminal', 'runWhere']],
  ['Window', ['minimise', 'maximise']],
  ['Help', ['guide', 'helpHere', 'line', 'keyList', 'whatsNew', 'line', 'about']],
];

/** The key press runs this item of the menu on Linux, or null: not a shortcut, or one the page runs. */
export const linuxShortcut = (e: KeyboardEvent, at: Place): string | null => shortcut(e, 'linux', 'menu', at);

/** The pane an id like `pane2` goes to (0 to 3), or null. */
export function paneOf(id: string): number | null {
  const m = /^pane([1-4])$/.exec(id);
  return m && Number(m[1]) - 1;
}

export interface MenuState {
  /** A document's text has an editor to act on. */
  editor: boolean;
  showHidden: boolean;
  /** A terminal is in front: the menu shows the keys that work in it. */
  terminal?: boolean;
  database?: boolean;
}

export function appMenu(state: MenuState, run: (id: string) => void): MenuGroup[] {
  const entry = (id: string): MenuEntry => {
    const c = COMMANDS.find((x) => x.id === id);
    const label = OWN[id] ?? c?.label;
    if (!label) throw new Error(`appMenu: no label for ${id}`);
    return {
      id,
      label,
      keys: keysOf(id, 'linux', state.terminal ? 'terminal' : 'editor'),
      // Find works without a document too: it goes to the header's search field.
      disabled: (!!c?.editor && !state.editor && id !== 'findReplace') || (!!c?.terminal && !state.terminal && !(c.database && state.database)),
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
