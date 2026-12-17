import { describe, it, expect } from 'vitest';
import {
  DEFAULT_DIAGRAM_LOOKS, MERMAID_LOOKS, PLANTUML_LOOKS, diagramLooksFrom, lookFor, ownAppearance, ownTheme,
  withPlantUmlTheme,
} from './diagramLooks';

describe('the diagram themes on offer (OCU-31)', () => {
  it('each engine has light and dark looks, the default first', () => {
    expect(MERMAID_LOOKS.light[0].id).toBe(DEFAULT_DIAGRAM_LOOKS.mermaidLight);
    expect(MERMAID_LOOKS.dark[0].id).toBe(DEFAULT_DIAGRAM_LOOKS.mermaidDark);
    expect(PLANTUML_LOOKS.light[0].id).toBe(DEFAULT_DIAGRAM_LOOKS.plantumlLight);
    expect(PLANTUML_LOOKS.dark[0].id).toBe(DEFAULT_DIAGRAM_LOOKS.plantumlDark);
    expect(MERMAID_LOOKS.dark.map((l) => l.id)).toEqual(['dark', 'neutral-dark']);
    expect(PLANTUML_LOOKS.dark.map((l) => l.id)).toEqual(['', 'cyborg', 'superhero']);
  });

  it('stored looks are cleaned one by one', () => {
    expect(diagramLooksFrom(undefined)).toEqual(DEFAULT_DIAGRAM_LOOKS);
    expect(diagramLooksFrom({ plantumlDark: 'superhero', mermaidLight: 42 })).toEqual({ ...DEFAULT_DIAGRAM_LOOKS, plantumlDark: 'superhero' });
    // A dark look stored as the light one is not a light look.
    expect(diagramLooksFrom({ mermaidLight: 'dark' }).mermaidLight).toBe('default');
  });

  it('picks the look for an engine and an appearance', () => {
    const looks = { mermaidLight: 'forest', mermaidDark: 'neutral-dark', plantumlLight: 'plain', plantumlDark: 'cyborg' };
    expect(lookFor(looks, 'mermaid', 'light')).toBe('forest');
    expect(lookFor(looks, 'mermaid', 'dark')).toBe('neutral-dark');
    expect(lookFor(looks, 'plantuml', 'light')).toBe('plain');
    expect(lookFor(looks, 'plantuml', 'dark')).toBe('cyborg');
  });
});

describe('a diagram that names its own theme keeps it', () => {
  it('Mermaid: front matter or an init directive', () => {
    expect(ownTheme('mermaid', '---\nconfig:\n  theme: forest\n---\ngraph TD')).toBe('forest');
    expect(ownTheme('mermaid', '---\ntitle: x\n---\ngraph TD')).toBeNull();
    expect(ownTheme('mermaid', "%%{init: {'theme': 'dark'}}%%\ngraph TD")).toBe('dark');
    expect(ownTheme('mermaid', '%%{ init: { "theme": "neutral" } }%%\ngraph TD')).toBe('neutral');
    expect(ownTheme('mermaid', 'graph TD\n  theme: not front matter')).toBeNull();
  });

  it('PlantUML: !theme', () => {
    expect(ownTheme('plantuml', '@startuml\n  !theme cyborg-outline\nA -> B\n@enduml')).toBe('cyborg-outline');
    expect(ownTheme('plantuml', '@startuml\nA -> B\n@enduml')).toBeNull();
  });

  it('its card follows that theme: dark themes on a dark card, the others on a light one', () => {
    expect(ownAppearance('mermaid', "%%{init: {'theme': 'dark'}}%%\ngraph TD")).toBe('dark');
    expect(ownAppearance('mermaid', '---\nconfig:\n  theme: forest\n---\ngraph TD')).toBe('light');
    expect(ownAppearance('plantuml', '!theme cyborg\nA -> B')).toBe('dark');
    expect(ownAppearance('plantuml', '!theme materia\nA -> B')).toBe('light');
    expect(ownAppearance('plantuml', 'A -> B')).toBeNull();
  });
});

describe('a PlantUML look goes in after @start', () => {
  it('after the first @start line, whatever the diagram type', () => {
    expect(withPlantUmlTheme('@startmindmap\n* a\n@endmindmap', 'plain')).toBe('@startmindmap\n!theme plain\n* a\n@endmindmap');
    expect(withPlantUmlTheme('@startuml diagram-name\nA -> B\n@enduml', 'cyborg')).toBe('@startuml diagram-name\n!theme cyborg\nA -> B\n@enduml');
  });

  it('not at all without a look, without @start, or over the diagram’s own theme', () => {
    expect(withPlantUmlTheme('@startuml\nA\n@enduml', '')).toBe('@startuml\nA\n@enduml');
    expect(withPlantUmlTheme('A -> B', 'plain')).toBe('A -> B');
    const own = '@startuml\n!theme mars\nA\n@enduml';
    expect(withPlantUmlTheme(own, 'plain')).toBe(own);
  });
});
