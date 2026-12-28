/**
 * The commands the search field lists after ">" (and among its results): the
 * menu bar's items, plus a few window actions with keys but no menu item.
 * Keep labels in step with src-tauri/src/menu.rs; the keys are in $lib/shortcuts. Each id is a
 * `menu-go` action (App runs those) or one of the window's own below.
 */
export interface AppCommand {
  id: string;
  label: string;
  /** The menu it is in, shown beside it. */
  menu: string;
  /** Needs a code editor in the active pane. */
  editor?: boolean;
  /** Needs a terminal in front. */
  terminal?: boolean;
  /** With `terminal`: a database in front will do too. */
  database?: boolean;
}

/** The Session menu's: they belong to the sessions' half, which is loaded for them. */
export const isSessionCommand = (id: string): boolean => COMMANDS.some((c) => c.id === id && c.menu === 'Session');

export const COMMANDS: AppCommand[] = [
  // Edit
  { id: 'find', label: 'Find…', menu: 'Edit' },
  { id: 'findReplace', label: 'Find and Replace…', menu: 'Edit', editor: true },
  { id: 'findInFiles', label: 'Find in Files…', menu: 'Edit' },
  { id: 'replaceHistory', label: 'Replace History…', menu: 'Edit' },
  { id: 'toggleNames', label: 'Search File Names Only', menu: 'Search' },
  // View
  { id: 'toggleSidebar', label: 'Toggle Sidebar', menu: 'View' },
  { id: 'split', label: 'New Pane on the Right', menu: 'View' },
  { id: 'splitDown', label: 'New Pane Below', menu: 'View' },
  { id: 'showHidden', label: 'Show Hidden Files', menu: 'View' },
  { id: 'refresh', label: 'Refresh Index', menu: 'View' },
  { id: 'closeColumn', label: 'Close Pane', menu: 'View' },
  { id: 'reopenClosed', label: 'Reopen Closed Tab', menu: 'View' },
  // Go
  { id: 'back', label: 'Back', menu: 'Go' },
  { id: 'forward', label: 'Forward', menu: 'Go' },
  { id: 'definition', label: 'Go to Definition', menu: 'Go', editor: true },
  { id: 'references', label: 'Find All References', menu: 'Go', editor: true },
  { id: 'rename', label: 'Rename Symbol…', menu: 'Go', editor: true },
  { id: 'symbolsInFile', label: 'Go to Symbol in File…', menu: 'Go', editor: true },
  { id: 'symbolsInWorkspace', label: 'Go to Symbol in Workspace…', menu: 'Go' },
  { id: 'goToLine', label: 'Go to Line…', menu: 'Go', editor: true },
  { id: 'bracket', label: 'Go to Bracket', menu: 'Go', editor: true },
  // Tools
  { id: 'inspect', label: 'Inspect Value', menu: 'Tools', editor: true },
  { id: 'generate', label: 'Generate…', menu: 'Tools', editor: true },
  { id: 'insertUuid', label: 'Insert UUID', menu: 'Tools', editor: true },
  { id: 'insertNow', label: 'Insert Current Time', menu: 'Tools', editor: true },
  { id: 'toggleInvisibles', label: 'Show Invisible Characters', menu: 'Tools', editor: true },
  { id: 'regexChecker', label: 'Regex Checker…', menu: 'Tools', editor: true },
  { id: 'runInTerminal', label: 'Run Selection in Terminal', menu: 'Tools', editor: true },
  { id: 'runWhere', label: 'Run In…', menu: 'Tools', editor: true },
  // Session (sessions/Sessions.svelte runs these; what depends on what is open is added there)
  { id: 'quickConnect', label: 'Quick Connect…', menu: 'Session' },
  { id: 'newHost', label: 'New SSH Host…', menu: 'Session' },
  { id: 'syncHosts', label: 'Sync with ~/.ssh/config Now', menu: 'Session' },
  { id: 'debugConnect', label: 'Connect with Debug…', menu: 'Session' },
  { id: 'newTunnel', label: 'New Tunnel…', menu: 'Session' },
  { id: 'splitWith', label: 'Split with…', menu: 'Session' },
  { id: 'hostFiles', label: 'Files of the Host', menu: 'Session', terminal: true },
  { id: 'macroList', label: 'Library', menu: 'Session' },
  { id: 'macroBar', label: 'Macro or Query Bar', menu: 'Session', terminal: true, database: true },
  { id: 'broadcast', label: 'Broadcast Input', menu: 'Session', terminal: true },
  { id: 'sessionLogs', label: 'Session Logs', menu: 'Session' },
  // File and app
  { id: 'newDocument', label: 'New Document', menu: 'File' },
  { id: 'newTerminal', label: 'New Terminal', menu: 'File' },
  { id: 'addFolder', label: 'Add Folder…', menu: 'File' },
  { id: 'indexUsage', label: 'Index Usage…', menu: 'View' },
  { id: 'settings', label: 'Settings…', menu: 'Kairo' },
  // Help
  { id: 'guide', label: 'Kairo Guide', menu: 'Help' },
  { id: 'helpHere', label: 'Help Here', menu: 'Help' },
  { id: 'keyList', label: 'Keyboard Shortcuts', menu: 'Help' },
  { id: 'whatsNew', label: 'What’s New', menu: 'Help' },
];
