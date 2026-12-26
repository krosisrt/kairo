/**
 * The keys the user changed (Settings › Shortcuts), kept in config.toml and followed by every window:
 * shortcuts.ts puts them in place of the list's own, so listeners and labels have them at once. The
 * menu bar of macOS reads them in src-tauri/src/menu.rs.
 */
import { listen } from '@tauri-apps/api/event';
import { getConfig, SHORTCUTS_CHANGED } from './tauri';

export interface OwnKeys {
  /** In place of the item's keys on this system; []: none. */
  keys?: string[];
  /** The same for its keys in a terminal, on Linux. */
  terminal?: string[];
}
export type KeyMap = Record<string, OwnKeys>;

let map = $state.raw<KeyMap>({});

export const own = {
  get map(): KeyMap { return map; },
  set map(next: KeyMap) { map = next; },
};

/** Reads them now and follows every change; returns the way to stop. */
export async function followKeys(): Promise<() => void> {
  const stop = await listen<KeyMap>(SHORTCUTS_CHANGED, (e) => { map = e.payload; });
  await getConfig().then((c) => { map = c.shortcuts ?? {}; }).catch(() => {});
  return stop;
}
