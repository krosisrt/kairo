import { describe, expect, it } from 'vitest';
import { exactHost, hostText, isAddress, rankHosts } from './hostSearch';
import type { Host } from './hosts.svelte';

const host = (alias: string, more: Partial<Host> = {}) => ({ alias, aliases: [], title: null, hostName: null, user: null, group: null, ...more }) as unknown as Host;
const list = [host('web-1', { hostName: '192.0.2.10', user: 'ops', group: 'Production' }), host('proxmox', { aliases: ['pve'] }), host('db', { title: 'Shop database' })];
const names = (q: string) => rankHosts(q, list, 5).map((f) => f.host.alias);

describe('hosts in the search field', () => {
  it('finds them by name, letters in order, address, folder and other names', () => {
    expect([names('web'), names('prx'), names('192.0'), names('produ'), names('pve'), names('shop')]).toEqual([['web-1'], ['proxmox'], ['web-1'], ['web-1'], ['proxmox'], ['db']]);
    expect(names('nothing')).toEqual([]);
    expect(rankHosts('web', list, 5)[0].marks).toEqual([[0, 3]]);
  });

  it('knows a name typed whole', () => {
    expect([exactHost('pve', list)?.alias, exactHost('web', list), exactHost('', list)]).toEqual(['proxmox', undefined, undefined]);
  });

  it('tells an address from words', () => {
    expect(['ops@192.0.2.10', 'ops@web:2222', 'ftps://nas/backup', 'ftp://nas'].map(isAddress)).toEqual([true, true, true, true]);
    expect(['web', '@name', 'a@b c', '-oX@y', 'http://a@b', 'ftp://'].map(isAddress)).toEqual([false, false, false, false, false, false]);
  });

  it('says where a host is', () => {
    expect(list.map(hostText)).toEqual(['ops@192.0.2.10', '', 'db']);
  });
});
