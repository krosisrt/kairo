/**
 * The commands the search field lists after ">" (and among its results): the
 * menu bar's items, plus a few window actions with keys but no menu item.
 * Keep labels and keys in step with src-tauri/src/menu.rs. Each id is a
 * `menu-go` action (App runs those) or one of the window's own below.
 */
export interface AppCommand {
  id: string;
  label: string;
  /** The menu it is in, shown beside it. */
  menu: string;
  keys?: string;
  /** Needs a code editor in the active pane. */
  editor?: boolean;
}

export const COMMANDS: AppCommand[] = [
  // Edit
  { id: 'find', label: 'Find…', menu: 'Edit', keys: '⌘F' },
  { id: 'findReplace', label: 'Find and Replace…', menu: 'Edit', keys: '⌥⌘F', editor: true },
  { id: 'findInFiles', label: 'Find in Files…', menu: 'Edit', keys: '⇧⌘F' },
  { id: 'replaceHistory', label: 'Replace History…', menu: 'Edit' },
  { id: 'toggleNames', label: 'Search File Names Only', menu: 'Search', keys: '⌥⌘N' },
  // View
  { id: 'toggleSidebar', label: 'Toggle Sidebar', menu: 'View', keys: '⌘B' },
  { id: 'split', label: 'New Pane on the Right', menu: 'View', keys: '⌘\\' },
  { id: 'splitDown', label: 'New Pane Below', menu: 'View', keys: '⌘⇧\\' },
  { id: 'showHidden', label: 'Show Hidden Files', menu: 'View', keys: '⇧⌘.' },
  { id: 'refresh', label: 'Refresh Index', menu: 'View', keys: '⌘R' },
  { id: 'closeColumn', label: 'Close Pane', menu: 'View' },
  { id: 'reopenClosed', label: 'Reopen Closed Tab', menu: 'View', keys: '⇧⌘T' },
  // Go
  { id: 'back', label: 'Back', menu: 'Go', keys: '⌃-' },
  { id: 'forward', label: 'Forward', menu: 'Go', keys: '⌃⇧-' },
  { id: 'definition', label: 'Go to Definition', menu: 'Go', keys: 'F12', editor: true },
  { id: 'references', label: 'Find All References', menu: 'Go', keys: '⇧F12', editor: true },
  { id: 'rename', label: 'Rename Symbol…', menu: 'Go', keys: 'F2', editor: true },
  { id: 'symbolsInFile', label: 'Go to Symbol in File…', menu: 'Go', keys: '⇧⌘O', editor: true },
  { id: 'symbolsInWorkspace', label: 'Go to Symbol in Workspace…', menu: 'Go', keys: '⌘T' },
  { id: 'goToLine', label: 'Go to Line…', menu: 'Go', keys: '⌃G', editor: true },
  { id: 'bracket', label: 'Go to Bracket', menu: 'Go', keys: '⇧⌘\\', editor: true },
  // Tools
  { id: 'inspect', label: 'Inspect Value', menu: 'Tools', keys: '⌘I', editor: true },
  { id: 'generate', label: 'Generate…', menu: 'Tools', editor: true },
  { id: 'insertUuid', label: 'Insert UUID', menu: 'Tools', editor: true },
  { id: 'insertNow', label: 'Insert Current Time', menu: 'Tools', editor: true },
  { id: 'toggleInvisibles', label: 'Show Invisible Characters', menu: 'Tools', editor: true },
  { id: 'regexChecker', label: 'Regex Checker…', menu: 'Tools', editor: true },
  { id: 'runInTerminal', label: 'Run Selection in Terminal', menu: 'Tools', keys: '⌃⌘↩', editor: true },
  { id: 'runInSkein', label: 'Run in Skein…', menu: 'Tools', editor: true },
  // File and app
  { id: 'newDocument', label: 'New Document', menu: 'File', keys: '⌘N' },
  { id: 'addFolder', label: 'Add Folder…', menu: 'File' },
  { id: 'settings', label: 'Settings…', menu: 'Kairo', keys: '⌘,' },
];
