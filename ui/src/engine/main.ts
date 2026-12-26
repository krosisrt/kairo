/**
 * The page of the hidden window that draws diagrams (src-tauri/src/drawing.rs): the only one that runs
 * Mermaid and PlantUML. It may call one command, `drawing_done`, and has no other way to the app.
 */
// Mermaid measures its labels in this page: with the app's stylesheets they take the room they will
// take in the preview.
import '@krosis/theme-kit/interface.css';
import '@krosis/theme-kit/controls.css';
import '../app.css';
import { invoke } from '@tauri-apps/api/core';
import type { Job } from '$lib/drawing';
import { renderMermaid } from '$lib/mermaid';
import { renderPlantUml } from '$lib/plantuml';

const draw = ({ lang, source, theme, look, htmlLabels }: Job): Promise<string> =>
  lang === 'mermaid' ? renderMermaid(source, { theme, look, htmlLabels }) : renderPlantUml(source, { theme, look });

const done = (id: number, ok: boolean, value: string) => invoke('drawing_done', { id, ok, value });

/** Test builds only (ci/app/drawing.mjs): what this page can reach, asked for as a diagram. */
async function probe(commands: string[]): Promise<string> {
  const yes = () => 'runs', no = () => 'refused';
  const reached: string[] = [];
  for (const c of commands) {
    const said = await invoke(c).then(() => '', (e) => String(e));
    if (!/not allowed|not found/i.test(said)) reached.push(c);
  }
  const script = document.createElement('script');
  script.textContent = 'window.__inline = 1';
  document.head.append(script);
  const storage = Object.keys(localStorage);
  localStorage.setItem('probe-of-the-drawing', '1');
  return JSON.stringify({
    reached, refused: commands.length - reached.length, storage,
    network: await fetch('https://example.com/', { mode: 'no-cors' }).then(yes, no),
    wasm: await WebAssembly.compile(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0])).then(yes, no),
    inline: '__inline' in window ? 'runs' : 'refused',
    evaluated: await Promise.resolve().then(() => new Function('return 1')()).then(yes, no),
  });
}

/** Called by drawing.rs. */
(window as unknown as { __draw: (id: number, job: Job) => void }).__draw = (id, job) => {
  const drawn = import.meta.env.VITE_UI_SHOTS && job.source.startsWith('kairo-probe ') ? probe(JSON.parse(job.source.slice(12))) : draw(job);
  drawn.then((svg) => done(id, true, svg), (e) => done(id, false, String(e?.message ?? e)));
};

// Number 0: the page has loaded.
void done(0, true, '');
