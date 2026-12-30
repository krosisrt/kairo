import type { MenuEntry } from '$lib/contextMenu';
import { groupHosts, isDatabase, isMissing, NO_FOLDER, type Host } from './hosts.svelte';

/**
 * Hosts in a menu as the host list has them: those in no folder, then a submenu for each folder. A title that
 * another host here has too, as its title or its name, has its own host's name beside it: a file of hosts can
 * bring any title, and a command goes to the one picked.
 */
export function hostTree(some: readonly Host[], folders: readonly string[], choose: (h: Host) => void): MenuEntry[] {
  const there = some.filter((h) => !isMissing(h));
  const same = (s: string) => s.trim().toLowerCase();
  const users = new Map<string, number>();
  for (const h of there) for (const n of new Set([h.alias, h.title ?? h.alias].map(same))) users.set(n, (users.get(n) ?? 0) + 1);
  const label = (h: Host) => (h.title && h.title !== h.alias && users.get(same(h.title))! > 1 ? `${h.title} — ${h.alias}` : h.title ?? h.alias);
  return groupHosts(there, folders).flatMap(({ name, hosts }): MenuEntry[] => {
    const items = hosts.map((h) => ({ label: label(h), action: () => choose(h) }));
    if (!items.length) return [];
    return name === NO_FOLDER ? [...items, 'separator'] : [{ label: name, submenu: items }];
  });
}

/** The hosts and databases to open, for the + beside the tabs. */
export function openMenu(all: readonly Host[], folders: readonly string[], open: (h: Host) => void): MenuEntry[] {
  const list = (label: string, some: Host[]): MenuEntry[] => {
    const submenu = hostTree(some, folders, open);
    return submenu.length ? [{ label, submenu }] : [];
  };
  return [...list('Hosts', all.filter((h) => !isDatabase(h.kind))), ...list('Databases', all.filter((h) => isDatabase(h.kind)))];
}
