import { defaultKeymap, historyKeymap, indentWithTab } from '@codemirror/commands';
import type { KeyBinding } from '@codemirror/view';

/**
 * The keys a document's text keeps for itself. ⌘/ belongs to the app (focus the file search), not to
 * comment toggling; ⌘I to the toolbox (Inspect), not to selecting the enclosing syntax node.
 */
export const TEXT_KEYS: readonly KeyBinding[] = [
  indentWithTab,
  ...historyKeymap,
  ...defaultKeymap.filter((b) => b.key !== 'Mod-/' && b.key !== 'Mod-i'),
];
