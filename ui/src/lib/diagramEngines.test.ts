import { describe, it, expect, vi, beforeEach } from 'vitest';

// Mermaid's engine, recorded: each render's site configuration and source.
const calls: string[] = [];
vi.mock('mermaid', () => ({
  default: {
    initialize: vi.fn((c: { theme: string }) => { calls.push(`init ${c.theme}`); }),
    render: vi.fn(async (_id: string, code: string) => {
      await new Promise((r) => setTimeout(r, 5));
      calls.push(`render ${code}`);
      return { svg: `<svg>${code}</svg>` };
    }),
  },
}));

const { renderMermaid, mermaidConfig } = await import('./mermaid');
const { plantUmlOptions, plantUmlRequest } = await import('./plantuml');

beforeEach(() => { calls.length = 0; });

describe('Mermaid in light or dark (OCU-31)', () => {
  it('light is Mermaid’s default theme, dark its dark one; output stays sanitised', () => {
    expect(mermaidConfig('light')).toMatchObject({ theme: 'default', securityLevel: 'strict', startOnLoad: false });
    expect(mermaidConfig('dark')).toMatchObject({ theme: 'dark', securityLevel: 'strict' });
  });

  it('sets the theme as the site’s, so a diagram’s own theme (front matter, a directive) still wins', async () => {
    await renderMermaid('graph TD; A-->B', { theme: 'dark' });
    expect(calls).toEqual(['init dark', 'render graph TD; A-->B']);
  });

  it('renders one at a time, each in its own theme', async () => {
    await Promise.all([
      renderMermaid('a', { theme: 'dark' }),
      renderMermaid('b', { theme: 'light' }),
    ]);
    expect(calls).toEqual(['init dark', 'render a', 'init default', 'render b']);
  });

  it('a failed render does not stop the next', async () => {
    const mermaid = (await import('mermaid')).default;
    vi.mocked(mermaid.render).mockRejectedValueOnce(new Error('Parse error'));
    await expect(renderMermaid('bad')).rejects.toThrow('Parse error');
    await expect(renderMermaid('good')).resolves.toBe('<svg>good</svg>');
  });

  it('light unless asked', async () => {
    await renderMermaid('c');
    expect(calls[0]).toBe('init default');
  });

  it('a Tree View is legible in dark: its labels and lines take the theme’s text colours', () => {
    const lum = (hex: string) => parseInt(hex.slice(1, 3), 16);
    for (const look of ['dark', 'neutral-dark']) {
      const tv = (mermaidConfig('dark', look).themeVariables as { treeView?: Record<string, string> }).treeView!;
      expect(lum(tv.labelColor), look).toBeGreaterThan(0xb0);
      expect(lum(tv.lineColor), look).toBeGreaterThan(0xb0);
    }
    // In light, Mermaid's own (black on white) stays.
    expect(mermaidConfig('light').themeVariables).toBeUndefined();
  });

  it('draws in the look chosen: Mermaid’s own themes, or Kairo’s neutral dark on its base theme', () => {
    expect(mermaidConfig('light', 'forest')).toMatchObject({ theme: 'forest', securityLevel: 'strict' });
    const nd = mermaidConfig('dark', 'neutral-dark');
    expect(nd).toMatchObject({ theme: 'base', securityLevel: 'strict' });
    expect(nd.themeVariables).toMatchObject({ darkMode: true });
    // A look from the other appearance, or one Kairo doesn't know: that appearance's first.
    expect(mermaidConfig('dark', 'forest')).toMatchObject({ theme: 'dark' });
    expect(mermaidConfig('light', 'sepia')).toMatchObject({ theme: 'default' });
  });

  it('a diagram naming its own theme keeps it: a look’s colours never paint over it', async () => {
    await renderMermaid('---\nconfig:\n  theme: forest\n---\ngraph TD', { theme: 'dark', look: 'neutral-dark' });
    expect(calls[0]).toBe('init default');
  });

  it('passes the look to the engine', async () => {
    await renderMermaid('d', { theme: 'dark', look: 'neutral-dark' });
    expect(calls[0]).toBe('init base');
  });
});

describe('PlantUML in light or dark (OCU-31)', () => {
  it('asks the engine for its dark mode', () => {
    expect(plantUmlOptions('dark')).toEqual({ dark: true });
    expect(plantUmlOptions('light')).toEqual({ dark: false });
  });

  it('a look puts its !theme after @start; dark keeps the engine’s dark mode on', () => {
    expect(plantUmlRequest('@startuml\nA -> B\n@enduml', 'dark', 'cyborg')).toEqual({
      source: '@startuml\n!theme cyborg\nA -> B\n@enduml', options: { dark: true },
    });
    expect(plantUmlRequest('@startuml\nA -> B\n@enduml', 'light', '')).toEqual({
      source: '@startuml\nA -> B\n@enduml', options: { dark: false },
    });
  });

  it('a diagram with its own !theme is drawn as written: no look, no dark mode on top', () => {
    const own = '@startuml\n!theme sketchy-outline\nA -> B\n@enduml';
    expect(plantUmlRequest(own, 'dark', 'cyborg')).toEqual({ source: own, options: { dark: false } });
  });
});
