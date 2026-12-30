/** What each item of shortcuts.json does, in words, in the order Settings › Shortcuts lists them. */
export const SHORTCUT_GROUPS: { title: string; items: Record<string, string> }[] = [
  {
    title: 'General',
    items: {
      newDocument: 'New document', newTerminal: 'New terminal', newWindow: 'New window', searchField: 'Search files and hosts', toggleNames: 'Search file names only',
      findInFiles: 'Find in files', toggleSidebar: 'Toggle sidebar', showHidden: 'Show hidden files', refresh: 'Refresh index', settings: 'Settings', helpHere: 'Help for what is in front',
      fullscreen: 'Full screen', quit: 'Quit',
    },
  },
  {
    title: 'Tabs & panes',
    items: {
      closeTab: 'Close tab', reopenClosed: 'Reopen closed tab', nextTab: 'Next tab', previousTab: 'Previous tab',
      ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [`tab${n}`, `Go to tab ${n}`])),
      split: 'New pane on the right', splitDown: 'New pane below',
      focusLeft: 'Go to the pane on the left', focusRight: 'Go to the pane on the right', focusUp: 'Go to the pane above', focusDown: 'Go to the pane below',
      ...Object.fromEntries([1, 2, 3, 4].map((n) => [`pane${n}`, `Go to pane ${n}`])),
    },
  },
  {
    title: 'Editing',
    items: {
      save: 'Save', saveAs: 'Save As…', undo: 'Undo', redo: 'Redo', cut: 'Cut', copy: 'Copy', paste: 'Paste', selectAll: 'Select all',
      find: 'Find in file', findReplace: 'Find and replace', pinHighlight: 'Highlight the selected text (on the fly)',
    },
  },
  {
    title: 'Tools',
    items: { inspect: 'Inspect the value at the cursor', tools: 'All tools', runInTerminal: 'Run the selection in the terminal' },
  },
  {
    title: 'Code',
    items: {
      definition: 'Go to definition', references: 'Find all references', rename: 'Rename symbol', back: 'Back', forward: 'Forward',
      symbolsInFile: 'Go to symbol in file', symbolsInWorkspace: 'Go to symbol in workspace', goToLine: 'Go to line', bracket: 'Go to matching bracket',
    },
  },
  { title: 'Folding', items: { fold: 'Fold', unfold: 'Unfold', foldAll: 'Fold all', unfoldAll: 'Unfold all' } },
  {
    title: 'Terminal',
    items: {
      terminalFind: 'Find in the terminal', terminalCopy: 'Copy in a terminal', terminalPaste: 'Paste in a terminal', hostFiles: 'The host’s files',
      macroList: 'The Library: macros, queries, aliases', sessionLogs: 'Session logs',
    },
  },
  { title: 'Zoom', items: { zoomIn: 'Zoom in', zoomOut: 'Zoom out', zoomReset: 'Reset zoom' } },
];

const WORDS: Record<string, string> = Object.assign({}, ...SHORTCUT_GROUPS.map((g) => g.items));
export const wordsOf = (id: string): string => WORDS[id] ?? id;
