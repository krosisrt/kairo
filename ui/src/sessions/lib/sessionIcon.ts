import { Database, FolderTree, type Icon, Play, Server, SquareTerminal } from '$lib/icons';
import type { SessionKind } from './tabInfo';

const ICONS: Record<SessionKind, Icon> = {
  local: SquareTerminal,
  ssh: Server,
  files: FolderTree,
  database: Database,
  replay: Play,
};

/** The mark of a session's tab: a shell on this machine and one on a host differ by it, not by colour,
 *  as a host's own colour takes the place of the kind's. */
export const sessionIcon = (kind: SessionKind): Icon => ICONS[kind];
