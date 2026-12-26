import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { lang: string; source: string; htmlLabels: boolean }[] = [];
let answer: (source: string) => Promise<string>;
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn((cmd: string, { job }: { job: (typeof calls)[number] }) => {
    expect(cmd).toBe('draw_diagram');
    calls.push(job);
    return answer(job.source);
  }),
}));
const { drawDiagram } = await import('./drawing');

beforeEach(() => {
  calls.length = 0;
  answer = async (s) => `<svg>${s}</svg>`;
});

describe('diagrams, asked of the drawing window', () => {
  it('sends the diagram with its theme and look', async () => {
    await expect(drawDiagram('mermaid', 'graph TD', { theme: 'dark', look: 'dark', htmlLabels: false })).resolves.toBe('<svg>graph TD</svg>');
    expect(calls).toEqual([{ lang: 'mermaid', source: 'graph TD', theme: 'dark', look: 'dark', htmlLabels: false }]);
  });

  it('rejects with the engine’s message as an Error, and goes on', async () => {
    answer = async (s) => { if (s === 'bad') throw 'Parse error on line 1'; return s; };
    await expect(drawDiagram('mermaid', 'bad')).rejects.toEqual(new Error('Parse error on line 1'));
    await expect(drawDiagram('mermaid', 'good')).resolves.toBe('good');
  });

  it('does not draw what nobody waits for any more', async () => {
    let finish = () => {};
    answer = (s) => new Promise((r) => { finish = () => r(s); });
    const first = drawDiagram('plantuml', '1');
    await vi.waitFor(() => expect(calls.length).toBe(1));
    // Typing goes on while 1 is drawn: 2 is given up before its turn, 3 is the text as it stands.
    const stop = new AbortController();
    const second = drawDiagram('plantuml', '2', { signal: stop.signal }).catch((e) => e.name);
    const third = drawDiagram('plantuml', '3');
    stop.abort();
    finish();
    await first;
    expect(await second).toBe('AbortError');
    await vi.waitFor(() => expect(calls.length).toBe(2));
    finish();
    await expect(third).resolves.toBe('3');
    expect(calls.map((c) => c.source)).toEqual(['1', '3']);
  });
});

describe('the drawing libraries', () => {
  // They run on text from documents: nothing but the drawing window's page may load them.
  it('are loaded by the drawing window’s page alone', () => {
    const files = import.meta.glob<string>('../**/*.{ts,svelte}', { query: '?raw', import: 'default', eager: true });
    const loads = Object.entries(files)
      .filter(([f]) => !/\.(test|d)\.ts$/.test(f))
      .filter(([, text]) => /(?:from|import)\s*\(?\s*'(?:mermaid|@plantuml\/[^']*|(?:\$lib|\.{1,2}(?:\/lib)?)\/(?:mermaid|plantuml))'/.test(
        text.replace(/^import type .*$/gm, ''),
      ))
      .map(([f]) => f);
    expect(loads.sort()).toEqual(['../engine/main.ts', './mermaid.ts', './plantuml.ts']);
  });
});
