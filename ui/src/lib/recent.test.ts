// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest';
import { ageOf, DEFAULT_RECENT_FOLDERS, folderName, recentCountFrom, recentFoldersFrom } from './recent';
import { loadSettings } from './settings';

describe('ageOf', () => {
  const now = Date.UTC(2026, 11, 23);
  const min = 60_000, h = 60 * min, d = 24 * h;
  it.each([
    [0, 'now'], [-5 * min, 'now'], [59_000, 'now'], [min, '1 min'], [59 * min, '59 min'], [h, '1 h'],
    [23 * h, '23 h'], [d, '1 d'], [13 * d, '13 d'], [14 * d, '2 w'], [59 * d, '8 w'], [60 * d, '2 mo'],
    [364 * d, '12 mo'], [365 * d, '1 y'], [800 * d, '2 y'],
  ])('%i ms ago is %s', (ago, text) => expect(ageOf(now - ago, now)).toBe(text));
});

it('names the folder a file is in', () => {
  expect(folderName('/Users/me/Downloads/a.md')).toBe('Downloads');
  expect(folderName('/a.md')).toBe('/');
});

describe('the settings', () => {
  beforeEach(() => localStorage.clear());

  it('settings from before it: off, 8 files, Downloads and Documents, no repositories', () => {
    localStorage.setItem('oculus-settings', JSON.stringify({ theme: 'dark' }));
    const s = loadSettings();
    expect(s.showRecent).toBe(false);
    expect(s.recentCount).toBe(8);
    expect(s.recentFolders).toEqual(DEFAULT_RECENT_FOLDERS);
    expect(s.recentRepos).toBe(false);
  });

  it('keeps an emptied folder list, and cleans a bad one', () => {
    expect(recentFoldersFrom([])).toEqual([]);
    expect(recentFoldersFrom(['~/a', 3, '', '~/a', '/b'])).toEqual(['~/a', '/b']);
    expect(recentFoldersFrom('nonsense')).toEqual(DEFAULT_RECENT_FOLDERS);
  });

  it('lists one of the offered counts', () => {
    expect(recentCountFrom(12)).toBe(12);
    expect(recentCountFrom(5000)).toBe(8);
    expect(recentCountFrom('5')).toBe(8);
  });
});
