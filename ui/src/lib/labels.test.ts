import { BUILTIN_SCHEME_LIST, COLOURS, contrastRatio, mix } from '@krosis/theme-kit';
import { describe, expect, it } from 'vitest';
import {
  canLabel, countLabels, filesWith, labelNamed, labelTerm, labelTyped, splitLabels, labelShowFrom, labelWords, LABEL_COLOURS, nextColour, TINTS, tintLayer, withChanges, type Label,
} from './labels';

const label = (id: number, name: string, colour = '#FF3B30', tint: Label['tint'] = 'light'): Label => ({ id, name, colour, tint });

describe('colours of labels', () => {
  it('are named in theme-kit, and stand out on light and dark', () => {
    expect(LABEL_COLOURS).toHaveLength(8);
    for (const c of LABEL_COLOURS) {
      expect(COLOURS, c.name).toContainEqual(c);
      for (const ground of ['#e9e9ed', '#ebebee', '#181818', '#121212']) expect(contrastRatio(c.hex, ground), `${c.name} on ${ground}`).toBeGreaterThan(2.5);
    }
  });

  it('gives a new label one not used yet, then the least used', () => {
    expect(nextColour([])).toBe(LABEL_COLOURS[0].hex);
    expect(nextColour([label(1, 'a', LABEL_COLOURS[0].hex.toLowerCase())])).toBe(LABEL_COLOURS[1].hex);
    const all = LABEL_COLOURS.map((c, i) => label(i, c.name, c.hex));
    expect(nextColour([...all, label(9, 'x', LABEL_COLOURS[0].hex)])).toBe(LABEL_COLOURS[1].hex);
  });

  it('leaves the text of every scheme readable at the strongest tint', () => {
    const strongest = Math.max(...TINTS.map((t) => t.amount));
    for (const s of BUILTIN_SCHEME_LIST) {
      const before = contrastRatio(s.foreground, s.background);
      for (const c of LABEL_COLOURS) {
        const after = contrastRatio(s.foreground, mix(s.background, c.hex, strongest));
        expect(after / before, `${s.name}, ${c.name}`).toBeGreaterThan(0.79);
        // Solarized and Everforest Light start close to 4.5: they go under it with Strong, not with Light.
        if (before > 5.7) expect(after, `${s.name}, ${c.name}`).toBeGreaterThan(4.5);
      }
    }
  });

  it('tints with a layer, and only with a colour that is one', () => {
    expect(tintLayer(label(1, 'a', '#ff0000', 'strong'))).toBe('linear-gradient(color-mix(in srgb, #ff0000 14%, transparent), color-mix(in srgb, #ff0000 14%, transparent))');
    expect(tintLayer(label(1, 'a', '#ff0000', 'off'))).toBeNull();
    expect(tintLayer(label(1, 'a', 'red;}', 'light'))).toBeNull();
    expect(tintLayer(undefined)).toBeNull();
  });
});

describe('files and their labels', () => {
  const files = new Map([['/a', [1, 2]], ['/b', [1]], ['/c', [2]]]);

  it('takes what changed', () => {
    const now = withChanges(files, [{ path: '/a', labels: [] }, { path: '/d', labels: [2] }]);
    expect([...now.keys()]).toEqual(['/b', '/c', '/d']);
    expect(files.size).toBe(3);
  });

  it('narrows to the files that have every label chosen', () => {
    expect([...filesWith(files, [1])]).toEqual(['/a', '/b']);
    expect([...filesWith(files, [1, 2])]).toEqual(['/a']);
  });

  it('counts them, all or of the files listed', () => {
    expect([...countLabels(files)]).toEqual([[1, 2], [2, 2]]);
    expect([...countLabels(files, new Set(['/a']))]).toEqual([[1, 1], [2, 1]]);
  });

  it('finds a label by name as the store does', () => {
    const list = [label(1, 'Run book'), label(2, 'Été')];
    expect(labelNamed(list, '  run   BOOK ')?.id).toBe(1);
    expect(labelNamed(list, 'ÉTÉ')?.id).toBe(2);
    expect(labelNamed(list, 'run')).toBeUndefined();
  });

  it('says them in words', () => {
    expect(labelWords([])).toBe('');
    expect(labelWords([label(1, 'a')])).toBe('Label: a');
    expect(labelWords([label(1, 'a'), label(2, 'b')])).toBe('Labels: a, b');
  });

  it('are for files only', () => {
    expect(['/a.md', 'untitled:1/x', 'kairo:guide', '', null].map(canLabel)).toEqual([true, false, false, false, false]);
    expect(['dots', 'row', 'page', 'x', undefined].map(labelShowFrom)).toEqual(['dots', 'row', 'page', 'page', 'page']);
  });
});

describe('label: in a search', () => {
  // The same as LABEL_QUERIES in tests/search_test.rs.
  it.each([
    ['label:runbook', 'runbook', ''],
    ['LABEL:Runbook disk  full', 'Runbook', 'disk full'],
    ['disk label:"two words" full', 'two words', 'disk full'],
    ['label:a label:b x', 'a|b', 'x'],
    ['"label:a" x', '', '"label:a" x'],
    ['"an open label:a', '', '"an open label:a'],
    ['mylabel:a', '', 'mylabel:a'],
    ['label: x', '', 'label: x'],
    ['label:"half', 'half', ''],
    ['label:été é', 'été', 'é'],
    ['labeél', '', 'labeél'],
  ])('%s', (query, names, text) => {
    const s = splitLabels(query);
    expect([s.names.join('|'), s.text]).toEqual([names, text]);
  });

  it('is text in a regular expression', () => {
    expect(splitLabels('label:a', true)).toEqual({ names: [], text: 'label:a' });
  });

  it('knows the one being typed', () => {
    expect(labelTyped('disk label:ru')).toEqual({ at: 5, part: 'ru' });
    expect(labelTyped('label:')).toEqual({ at: 0, part: '' });
    expect(labelTyped('label:"two w')).toEqual({ at: 0, part: 'two w' });
    for (const q of ['label:a ', 'label:"two w"', '"some label:a', 'mylabel:a', '']) expect(labelTyped(q), q).toBeNull();
    expect([labelTerm('a'), labelTerm('two words')]).toEqual(['label:a', 'label:"two words"']);
  });
});
