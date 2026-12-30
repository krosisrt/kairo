/** The + beside the tabs: what to open in this pane. */
import { showContextMenu } from './contextMenu';
import { layout } from './layout.svelte';
import { keysOf } from './shortcuts';
import { sessions } from '$sessions/bridge.svelte';

/** Runs a command of the app (App's `runCommand`). Set once by App. */
let run: (id: string) => void = () => {};
export function configureNewMenu(command: (id: string) => void): void {
  run = command;
}

export async function openNewMenu(paneId: string, at: { x: number; y: number }): Promise<void> {
  // All of it opens in the focused pane: the one the button is in.
  layout.setActivePane(paneId);
  const hosts = await (await sessions.want()).openEntries();
  const command = (label: string, id: string) => ({ label, accelerator: keysOf(id), action: () => run(id) });
  await showContextMenu([
    command('New Document', 'newDocument'),
    command('New Terminal', 'newTerminal'),
    'separator',
    ...hosts,
    command('Quick Connect…', 'quickConnect'),
    'separator',
    command('Reopen Closed Tab', 'reopenClosed'),
  ], at);
}
