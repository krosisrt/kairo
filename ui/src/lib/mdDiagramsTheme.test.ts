import { describe, it, expect, vi } from 'vitest';

vi.mock('./mermaid', () => ({ renderMermaid: vi.fn(async () => '<svg>m</svg>') }));
vi.mock('./plantuml', () => ({ renderPlantUml: vi.fn(async () => '<svg>p</svg>') }));

const { renderMermaid } = await import('./mermaid');
const { renderPlantUml } = await import('./plantuml');
const { renderDiagramBlock, blockSource, blockCards, injectDiagramSvgs } = await import('./mdDiagrams');

describe('a Markdown diagram block in light or dark (OCU-31)', () => {
  it('passes the theme to the engine of its language', async () => {
    await renderDiagramBlock({ lang: 'mermaid', code: 'graph TD; A-->B' }, 'dark');
    expect(renderMermaid).toHaveBeenLastCalledWith('graph TD; A-->B', { theme: 'dark', look: 'dark' });
    await renderDiagramBlock({ lang: 'plantuml', code: 'A -> B' }, 'dark');
    expect(renderPlantUml).toHaveBeenLastCalledWith('@startuml\nA -> B\n@enduml', { theme: 'dark', look: '' });
  });

  it('is light unless asked', async () => {
    await renderDiagramBlock({ lang: 'plantuml', code: '@startuml\nA -> B\n@enduml' });
    expect(renderPlantUml).toHaveBeenLastCalledWith('@startuml\nA -> B\n@enduml', { theme: 'light', look: '' });
  });

  it('in the look chosen for that engine and appearance', async () => {
    const looks = { mermaidLight: 'forest', mermaidDark: 'neutral-dark', plantumlLight: 'plain', plantumlDark: 'cyborg' };
    await renderDiagramBlock({ lang: 'mermaid', code: 'graph TD' }, 'dark', looks);
    expect(renderMermaid).toHaveBeenLastCalledWith('graph TD', { theme: 'dark', look: 'neutral-dark' });
    await renderDiagramBlock({ lang: 'plantuml', code: 'A -> B' }, 'light', looks);
    expect(renderPlantUml).toHaveBeenLastCalledWith('@startuml\nA -> B\n@enduml', { theme: 'light', look: 'plain' });
  });

  it('a block in its own theme gets that theme’s card; the others the view’s', () => {
    const cards = blockCards([
      { lang: 'mermaid', code: '---\nconfig:\n  theme: forest\n---\ngraph TD' },
      { lang: 'plantuml', code: '!theme cyborg\nA -> B' },
      { lang: 'mermaid', code: 'graph TD' },
    ], 'dark');
    expect(cards).toEqual(['light', 'dark', 'dark']);
  });

  it('each diagram carries its card’s colours', () => {
    const html = '<div class="md-diagram" data-diagram="0"></div>';
    const out = injectDiagramSvgs(html, ['<svg viewBox="0 0 100 50"></svg>'], { cards: ['light'] });
    expect(out).toContain('style="--dw: 100px; --diagram-card: #ffffff; --diagram-ink: #1c1c1e"');
    expect(injectDiagramSvgs(html, ['<svg viewBox="0 0 100 50"></svg>'])).toContain('style="--dw: 100px"');
  });

  it('PlantUML gets its envelope only when it has none', () => {
    expect(blockSource({ lang: 'plantuml', code: 'A -> B' })).toBe('@startuml\nA -> B\n@enduml');
    expect(blockSource({ lang: 'plantuml', code: '@startmindmap\n* a\n@endmindmap' })).toBe('@startmindmap\n* a\n@endmindmap');
    expect(blockSource({ lang: 'mermaid', code: 'graph TD' })).toBe('graph TD');
  });
});
