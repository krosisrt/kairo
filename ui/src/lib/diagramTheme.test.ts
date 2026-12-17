import { describe, it, expect } from 'vitest';
import {
  DIAGRAM_CARD, diagramChoiceFor, forgetDiagramChoices, hasDiagramOverride, isDiagramChoice,
  resolveDiagramTheme, setDiagramChoice,
} from './diagramTheme.svelte';

describe('which theme a diagram is drawn in (OCU-31)', () => {
  it('follow takes what the notes show; light and dark are fixed', () => {
    expect(resolveDiagramTheme('follow', 'dark')).toBe('dark');
    expect(resolveDiagramTheme('follow', 'light')).toBe('light');
    expect(resolveDiagramTheme('light', 'dark')).toBe('light');
    expect(resolveDiagramTheme('dark', 'light')).toBe('dark');
  });

  it('knows its three choices', () => {
    expect(['follow', 'light', 'dark'].every(isDiagramChoice)).toBe(true);
    expect(isDiagramChoice('auto')).toBe(false);
    expect(isDiagramChoice(undefined)).toBe(false);
  });

  it('cards: white for light, dark for dark, each with readable ink', () => {
    expect(DIAGRAM_CARD.light.card).toBe('#ffffff');
    expect(DIAGRAM_CARD.dark.card).not.toBe(DIAGRAM_CARD.light.card);
    expect(DIAGRAM_CARD.dark.ink).not.toBe(DIAGRAM_CARD.dark.card);
  });
});

describe('a view overrides the default until the app quits', () => {
  it('a view without a choice uses the default', () => {
    expect(diagramChoiceFor('t1', 'follow')).toBe('follow');
    expect(diagramChoiceFor(null, 'dark')).toBe('dark');
    expect(hasDiagramOverride('t1')).toBe(false);
  });

  it('a choice holds for that view only', () => {
    setDiagramChoice('t2', 'light', 'follow');
    expect(diagramChoiceFor('t2', 'follow')).toBe('light');
    expect(hasDiagramOverride('t2')).toBe(true);
    expect(diagramChoiceFor('t3', 'follow')).toBe('follow');
  });

  it('choosing what the default gives clears it, so nothing lingers', () => {
    setDiagramChoice('t4', 'dark', 'follow');
    setDiagramChoice('t4', 'follow', 'follow');
    expect(hasDiagramOverride('t4')).toBe(false);
  });

  it('follow can override a fixed default', () => {
    setDiagramChoice('t5', 'follow', 'light');
    expect(diagramChoiceFor('t5', 'light')).toBe('follow');
    expect(hasDiagramOverride('t5')).toBe(true);
  });

  it('a closed view forgets its choice', () => {
    setDiagramChoice('t6', 'dark', 'follow');
    setDiagramChoice('t7', 'dark', 'follow');
    forgetDiagramChoices(new Set(['t7']));
    expect(hasDiagramOverride('t6')).toBe(false);
    expect(hasDiagramOverride('t7')).toBe(true);
  });
});
