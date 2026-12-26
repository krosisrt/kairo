/**
 * Where things dragged onto the split view land (TK9). theme-kit's drag controller and SplitView
 * find the place under the pointer (a `Hit`: a pane, and its tab row at a slot, its centre, or an
 * edge) and draw the verdict; these say what Kairo does there.
 */
import type { Hit, Side, Zone } from '@krosis/theme-kit';
import { layout } from './layout.svelte';

export interface Verdict {
  ok: boolean;
  label?: string;
}

const SIDE_LABEL: Record<Side, string> = {
  left: 'New pane on the left',
  right: 'New pane on the right',
  up: 'New pane above',
  down: 'New pane below',
};

export function isSide(zone: Zone): zone is Side {
  return zone === 'left' || zone === 'right' || zone === 'up' || zone === 'down';
}

/**
 * A tab (`tabId`, from `fromPane`) over `hit`: any tab row takes it at that slot; another pane's
 * body takes it at the end of its row; an edge makes a new pane there when there is room. Its own
 * pane's body, and its own edge when it is the only tab there, are no target (nothing drawn).
 */
export function checkTabDrop(tabId: string, fromPane: string, hit: Hit): Verdict | null {
  if (hit.zone === 'row') return { ok: true };
  if (hit.zone === 'centre') return hit.paneId === fromPane ? null : { ok: true };
  if (hit.paneId === fromPane && (layout.paneById(fromPane)?.tabs.length ?? 0) <= 1) return null;
  return layout.canSplit(hit.paneId, hit.zone, tabId)
    ? { ok: true, label: SIDE_LABEL[hit.zone] }
    : { ok: false, label: 'No room' };
}

/** Do what `checkTabDrop` said yes to. */
export function dropTab(tabId: string, fromPane: string, hit: Hit): void {
  if (hit.zone === 'row') layout.moveTab(fromPane, tabId, hit.paneId, hit.index);
  else if (hit.zone === 'centre') layout.moveTab(fromPane, tabId, hit.paneId);
  else layout.moveTabToNewPane(fromPane, tabId, hit.zone, hit.paneId);
}

/** The panel of a host's files at this place, if one is on top there: what is dropped on it from
 *  Finder is uploaded by it (FilesPanel), and is not for the window to open. */
export const uploadsAt = (x: number, y: number): Element | null => document.elementFromPoint(x, y)?.closest('[data-uploads]') ?? null;

/** Files from Finder over `hit`: a pane takes them; an edge makes a new pane for them. */
export function checkFileDrop(hit: Hit): Verdict {
  if (!isSide(hit.zone)) return { ok: true };
  return layout.canSplit(hit.paneId, hit.zone)
    ? { ok: true, label: SIDE_LABEL[hit.zone] }
    : { ok: false, label: 'No room' };
}

/**
 * Files dropped at `hit`: focus where they open, the caller then opens them in the focused pane.
 * On an edge with room that is a new, empty pane there; else the pane under the pointer.
 */
export function focusFileDrop(hit: Hit | null): void {
  if (!hit) return;
  if (isSide(hit.zone) && layout.addEmptyPane(hit.paneId, hit.zone)) return;
  layout.setActivePane(hit.paneId);
}

/**
 * A file dragged from the sidebar (the tree or Pinned) and dropped at `hit`: on an edge with room,
 * a new pane there opens it; on a tab row it opens at that slot; on a pane's body, at the end of
 * its row. Already open there, it is shown instead. Where it opens gets the focus.
 */
export function dropFile(path: string, hit: Hit): void {
  if (isSide(hit.zone) && layout.addEmptyPane(hit.paneId, hit.zone)) {
    layout.openFile(path);
    return;
  }
  layout.receiveTab(path, 'source', { paneId: hit.paneId, index: hit.zone === 'row' ? hit.index : undefined });
}
