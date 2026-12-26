import { Database, FolderTree, type Icon, Play, SquareTerminal } from '$lib/icons';
import type { SessionKind } from './tabInfo';

const ICONS: Record<SessionKind, Icon> = {
  local: SquareTerminal,
  ssh: SquareTerminal,
  files: FolderTree,
  database: Database,
  replay: Play,
};

/** The mark of a session's tab. */
export const sessionIcon = (kind: SessionKind): Icon => ICONS[kind];
