import { describe, it, expect, vi } from 'vitest';
import { stdlibLoader, unsupportedFile } from './plantuml';
import { splitPlantUmlPages } from './plantumlPages';

describe('stdlibLoader (the engine asks it for on-demand files)', () => {
  it('answers a library Kairo does not ship with a refusal, never the engine’s own script tag', () => {
    const ok = vi.fn();
    const fail = vi.fn();
    expect(stdlibLoader('tupadr3.min.js', ok, fail)).toBe(true);
    expect(ok).not.toHaveBeenCalled();
    expect(fail).toHaveBeenCalledWith('The PlantUML library <tupadr3/…> is not included in Kairo (C4 is).');
  });

  it('names an unknown support file as such', () => {
    expect(unsupportedFile('other.js')).toBe('PlantUML asked for other.js, which Kairo does not provide.');
  });
});

describe('splitPlantUmlPages', () => {
  it('keeps a single-page diagram whole', () => {
    const src = '@startuml\nA -> B\n@enduml';
    expect(splitPlantUmlPages(src)).toEqual([src]);
  });
});
