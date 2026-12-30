import { expect, it } from 'vitest';
import source from '../../../../skein/src/settings.rs?raw';
import { settingWords, WORDS } from './settingWords';

it('names settings as the details do, two under one name once', () => {
  expect(settingWords(['theme', 'terminal', 'font_size', 'new_one'])).toEqual(['terminal colours', 'font size', 'new one']);
});

it('has words for every setting a host can have', () => {
  const layer = /pub struct Layer \{([\s\S]*?)\n\}/.exec(source)![1];
  const keys = [...layer.matchAll(/^ {4}pub (\w+):/gm)].map((m) => m[1]);
  expect(keys.length).toBeGreaterThan(20);
  // The kept password's name stays, and is not listed; `other` holds what this version does not know.
  expect(keys.filter((k) => !['login_secret', 'other'].includes(k) && !(k in WORDS))).toEqual([]);
});
