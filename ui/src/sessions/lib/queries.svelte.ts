/**
 * The saved queries of this window (SKEIN-68): the core's list, read again on every
 * `hosts-changed` (a query saved here, in another window or in another editor; a host renamed).
 */
import { invoke } from '@tauri-apps/api/core';
import type { QueryFile } from './queries';

export const queries = $state<{ files: QueryFile[] }>({ files: [] });

export async function loadQueries(): Promise<void> {
  try {
    queries.files = await invoke<QueryFile[]>('queries_list');
  } catch (e) {
    console.error('the saved queries were not read:', e);
  }
}

/** Reads them now and on every change. */
export async function watchQueries(): Promise<void> {
  void loadQueries();
  try {
    const { listen } = await import('@tauri-apps/api/event');
    await listen('hosts-changed', () => void loadQueries());
  } catch {
    /* outside Tauri */
  }
}
