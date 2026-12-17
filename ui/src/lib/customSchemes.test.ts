import { describe, expect, it } from 'vitest';
import { type Scheme, builtinScheme, formatScheme } from '@krosis/theme-kit';
import { readCustomSchemes } from './customSchemes.svelte';
import { classicNotesColors, notesPaint, resolveNotes } from './notesTheme';

const nord = builtinScheme('nord') as Scheme;
const mine: Scheme = { ...nord, id: 'my-nord', name: 'My Nord', background: '#102030' };

describe('the schemes folder', () => {
  it('reads scheme files by their file name', () => {
    const r = readCustomSchemes([{ id: 'my-nord', text: formatScheme(mine) }]);
    expect(r.problems).toEqual({});
    expect(r.byId['my-nord']).toMatchObject({ id: 'my-nord', name: 'My Nord', background: '#102030' });
  });

  it('leaves out a file that is not a scheme, or is named as a built-in, and says why', () => {
    const r = readCustomSchemes([
      { id: 'broken', text: 'name = "x"\n' },
      { id: 'nord', text: formatScheme(mine) },
      { id: 'my-nord', text: formatScheme(mine) },
    ]);
    expect(Object.keys(r.byId)).toEqual(['my-nord']);
    expect(r.problems.broken).toBeTruthy();
    expect(r.problems.nord).toMatch(/built-in/);
  });
});

describe('a custom scheme in the notes', () => {
  const colors = { ...classicNotesColors(), background: 'scheme' as const, dark: { scheme: 'my-nord' } };
  const settings = { notesColors: colors, notesFont: 'system', codeFont: 'system' };
  const mac = { osDark: true, opacity: 100, strength: 3, material: true };

  it('is painted when the folder has it', () => {
    const paint = notesPaint(settings, 'dark', mac, undefined, { 'my-nord': mine });
    expect(paint.props['--content-bg']).toBe('#102030');
    expect(resolveNotes(colors, 'dark', 3, undefined, { 'my-nord': mine }).missing).toBe(false);
  });

  it('falls back to Graphite, marked missing, when the file is gone', () => {
    const r = resolveNotes(colors, 'dark', 3);
    expect(r.missing).toBe(true);
    expect(r.id).toBe('graphite-dark');
  });
});
