/**
 * OCU-42: every PlantUML template of the Add menu (lib/components/catalog.ts), rendered by the
 * bundled engine through Kairo's own loader (lib/plantuml.ts), light and dark, as a preview does.
 * Built with the app's Vite settings (vite.render-check.config.ts) and run in a real WebKit by
 * scripts/render-plantuml.mjs, which reads `window.__RENDER_CHECK__`. The engine needs a browser:
 * not Node, not jsdom.
 */
import { PLANTUML, plainText } from '$lib/components/catalog';
import { renderPlantUml } from '$lib/plantuml';
import { diagramText, type Related } from '../src/sessions/lib/relations';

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
  out.push(await hostile('light'), await hostile('dark'));
  return out;
}

/** Names a hostile database may have: each is drawn as it is, and is nothing else in the diagram. */
const NAMES = [
  'a\n}\nt9 --o{ t0', '!include <C4/C4>', '!$x = 1', '%getenv("HOME")', '%load_json("x")', '[[http://x.example click]]', 'http://x.example/a', '<img:http://x.example/a.png>',
  '<img src="x">', '<$sprite>', '<&heart>', '<:smile:>', '<b>bold</b>', '<color:red>red', '<U+0041>', '&#65;&lt;', '**b** //i// ""m"" --s-- ~~w~~', '__under__', '~x', "'quote", "/' x '/", '\\n x \\',
  '@enduml', '```', '}', '{', '{static} x', '{field}', '..', '--', '==', '|= a | b |', '<<PK>>', '# x', '* x', '+x', '$x', 'end', 'a : b', 'é 令牌', '\u202egnp',
];
/** `relations.ts` escapes a database's names: what the engine makes of them only the engine can tell. */
async function hostile(theme: 'light' | 'dark'): Promise<Rendered> {
  const r: Rendered = { id: 'relations', label: 'A hostile database', theme, ok: false, error: null, bytes: 0 };
  try {
    const table = (name: string, columns: string[]): Related => ({ schema: 's', name, kind: 'table', columns: columns.map((c) => ({ name: c, typeName: c, key: false, foreign: true })) });
    const tables = [table('all', NAMES), ...NAMES.map((n) => table(n, [n]))];
    const links = NAMES.map((n, i) => ({ name: n, from: 0, to: i + 1, fromColumns: [n], toColumns: [n], unique: false, optional: false }));
    links.push(...NAMES.map((n, i) => ({ ...links[i], from: i + 1 })));
    const svg = await renderPlantUml(diagramText({ tables, links, found: tables.length, alone: 0 }, 's', true)!, { theme });
    r.bytes = svg.length;
    const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
    const flat = (s: string) => s.replace(/[\s\u00a0\u200b]+/g, '');
    const said = flat(Array.from(doc.querySelectorAll('text'), (t) => t.textContent ?? '').join(''));
    const wrong = [
      ...Array.from(doc.querySelectorAll('a, image, script, foreignObject'), (e) => `a <${e.localName}>`),
      ...NAMES.filter((n) => said.split(flat(n)).length < 6).map((n) => `not as it is: ${JSON.stringify(n)}`),
    ];
    const boxes = doc.querySelectorAll('g.entity').length;
    const lines = doc.querySelectorAll('g.link').length;
    if (boxes !== tables.length) wrong.push(`${boxes} boxes of ${tables.length}`);
    if (lines !== links.length) wrong.push(`${lines} lines of ${links.length}`);
    if (wrong.length) r.error = `${wrong.join('; ')} IN ${said.slice(0, 3000)}`;
    else r.ok = true;
  } catch (e) {
    r.error = e instanceof Error ? e.message : String(e);
  }
  return r;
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
