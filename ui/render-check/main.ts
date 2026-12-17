/**
 * OCU-42: every PlantUML template of the Add menu (lib/components/catalog.ts), rendered by the
 * bundled engine through Kairo's own loader (lib/plantuml.ts), light and dark, as a preview does.
 * Built with the app's Vite settings (vite.render-check.config.ts) and run in a real WebKit by
 * scripts/render-plantuml.mjs, which reads `window.__RENDER_CHECK__`. The engine needs a browser:
 * not Node, not jsdom.
 */
import { PLANTUML, plainText } from '$lib/components/catalog';
import { renderPlantUml } from '$lib/plantuml';

export interface Rendered {
  id: string;
  label: string;
  theme: 'light' | 'dark';
  ok: boolean;
  /** The engine's message, or what the drawing says went wrong. */
  error: string | null;
  bytes: number;
}

/** What the engine draws instead of the diagram when it cannot read one, though it "succeeds". */
const DRAWN_ERROR = /Syntax Error|Unsupported diagram|An error has occured|Cannot (find|include)|Diagram not supported/i;

/** The text a drawing shows (its <text> elements). */
function textOf(svg: string): string {
  const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
  return Array.from(doc.querySelectorAll('text'), (t) => t.textContent ?? '').join(' ');
}

async function run(): Promise<Rendered[]> {
  const out: Rendered[] = [];
  for (const c of PLANTUML) {
    for (const theme of ['light', 'dark'] as const) {
      const r: Rendered = { id: c.id, label: c.label, theme, ok: false, error: null, bytes: 0 };
      try {
        const svg = await renderPlantUml(plainText(c.template), { theme });
        r.bytes = svg.length;
        const drawn = textOf(svg).match(DRAWN_ERROR);
        if (!svg.includes('<svg')) r.error = 'no SVG';
        else if (drawn) r.error = `the drawing says: ${textOf(svg).slice(0, 300)}`;
        else r.ok = true;
      } catch (e) {
        r.error = e instanceof Error ? e.message : String(e);
      }
      out.push(r);
    }
  }
  return out;
}

const w = window as unknown as { __RENDER_CHECK__?: { done: boolean; results: Rendered[]; error: string | null } };
w.__RENDER_CHECK__ = { done: false, results: [], error: null };
run()
  .then((results) => {
    w.__RENDER_CHECK__ = { done: true, results, error: null };
    document.getElementById('out')!.textContent = JSON.stringify(results, null, 1);
  })
  .catch((e) => {
    w.__RENDER_CHECK__ = { done: true, results: [], error: String(e) };
  });
