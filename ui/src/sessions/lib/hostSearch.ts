/**
 * The hosts in the window's search field (⌘K; docs/one-app/PLAN.md §6): found by name, address, folder
 * or other name, and the last targets opened. A small chunk of its own, read when the field is first
 * used: the terminals' chunk comes only with a choice (`bridge.svelte.ts`).
 */
import { toRanges } from '$lib/fuzzy';
import { sessions } from './bridge.svelte';
import { hosts, type Host } from './hosts.svelte';
import { hostScore, recentTargets } from './palette';

export interface FoundHost {
  host: Host;
  score: number;
  /** Matched parts of its name. */
  marks: [number, number][];
}

/** Hosts for `query`, best first. */
export function rankHosts(query: string, list: readonly Host[], limit: number): FoundHost[] {
  const out: FoundHost[] = [];
  for (const host of list) {
    const m = hostScore(query, { name: host.alias, others: [host.title ?? '', host.hostName ?? '', ...host.aliases, host.group ?? ''].filter(Boolean) });
    if (m) out.push({ host, score: m.score, marks: toRanges(m.positions) });
  }
  return out.sort((a, b) => b.score - a.score).slice(0, limit);
}

/** The host named exactly so, by any of its names. */
export const exactHost = (query: string, list: readonly Host[]): Host | undefined => {
  const q = query.trim();
  return q ? list.find((h) => h.alias === q || h.aliases.includes(q)) : undefined;
};

/** Typed text that is an address, not words to search for: user@host, user@host:port, ftp://, ftps://. */
export const isAddress = (query: string): boolean => /^([^\s@:/-][^\s@:/]*@[^\s@/]+|ftps?:\/\/[^\s/]\S*)$/i.test(query.trim());

/** What the host is reached at, for its row. */
export function hostText(h: Host): string {
  const at = `${h.user ? `${h.user}@` : ''}${h.hostName ?? ''}`;
  return [h.title ? h.alias : '', at === h.alias ? '' : at].filter(Boolean).join(' · ');
}

export const hostSearch = {
  get list(): readonly Host[] {
    return hosts.list.hosts;
  },
  /** The last targets opened: hosts by their name, and typed addresses. */
  recents(query: string, max: number): { target: string; host?: Host }[] {
    return recentTargets(hosts.recents, (t) => !!hosts.find(t), query, max).map((target) => ({ target, host: hosts.find(target) }));
  },
  /** The field opened. With the terminals' chunk there the list follows the config by itself. */
  read(): void {
    if (!sessions.ui || !hosts.loaded) void hosts.load();
    void hosts.loadRecents();
  },
};
