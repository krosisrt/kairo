import { describe, expect, it } from 'vitest';
import type { Host } from './hosts.svelte';
import { hostTree, openMenu } from './openMenu';

const host = (alias: string, more: Partial<Host> = {}) => ({ alias, aliases: [], group: null, title: null, ...more }) as Host;

describe('the hosts in the menu of +', () => {
  it('has them in their folders, databases apart, none that is gone from the config', () => {
    const opened: string[] = [];
    const menu = openMenu(
      [host('web', { group: 'Lab' }), host('nas', { title: 'Storage' }), host('shop', { kind: 'postgres' }), host('gone', { state: 'missing' })],
      ['Empty', 'Lab'],
      (h) => opened.push(h.alias),
    );
    const names = (list: ReturnType<typeof openMenu>): unknown[] => list.map((e) => (typeof e === 'string' ? e : 'submenu' in e ? [e.label, names(e.submenu)] : 'label' in e ? e.label : e));
    expect(names(menu)).toEqual([['Hosts', ['Storage', 'separator', ['Lab', ['web']]]], ['Databases', ['shop', 'separator']]]);
    const [hosts] = menu;
    const first = typeof hosts === 'object' && 'submenu' in hosts ? hosts.submenu[0] : null;
    if (typeof first === 'object' && first && 'action' in first) first.action();
    expect(opened).toEqual(['nas']);
  });
  it('names the host beside a title that is not its alone', () => {
    const labels = (...hosts: Host[]) => hostTree(hosts, [], () => {}).flatMap((e) => (typeof e === 'object' && 'label' in e ? [e.label] : []));
    expect(labels(host('db1', { title: 'Shop' }), host('db2', { title: 'shop ' }), host('web', { title: 'Site' }))).toEqual(['Shop — db1', 'shop  — db2', 'Site']);
    expect(labels(host('prod'), host('evil', { title: 'prod' }), host('nas', { title: 'nas' })).sort()).toEqual(['nas', 'prod', 'prod — evil']);
  });
  it('is not there without any', () => {
    expect(openMenu([], ['Lab'], () => {})).toEqual([]);
  });
});
