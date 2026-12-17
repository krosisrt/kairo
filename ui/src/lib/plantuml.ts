/**
 * Lazy loader + render wrapper for @plantuml/core (pure-JS PlantUML, TeaVM-compiled).
 *
 * The engine (~3 MB) and the Viz.js layout script (~1.4 MB) are dynamically
 * imported only on the first diagram render, so they never affect startup.
 * `viz-global.js` must be loaded as a *classic* script (it registers a global
 * the engine relies on), so we inject a <script> tag rather than ESM-import it.
 */

import type { DiagramTheme } from './diagramTheme.svelte';
import { ownTheme, withPlantUmlTheme } from './diagramLooks';

interface PlantUmlModule {
  renderToString(
    lines: string[],
    onSuccess: (svg: string) => void,
    onError: (message: string) => void,
    options?: { dark?: boolean } | null,
  ): void;
}

/** The engine's options for `theme` (its own dark mode: @plantuml/core GITHUB_INTEGRATION.md). */
export function plantUmlOptions(theme: DiagramTheme): { dark: boolean } {
  return { dark: theme === 'dark' };
}

/**
 * What the engine gets for `theme` in `look` (lib/diagramLooks): a diagram that names its own
 * `!theme` is drawn as written (no dark mode on top); otherwise the look's `!theme`, if any, goes
 * in, and dark asks for the engine's dark mode as well (the look of 2026-12-13 had both).
 */
export function plantUmlRequest(source: string, theme: DiagramTheme, look = ''): { source: string; options: { dark: boolean } } {
  if (ownTheme('plantuml', source)) return { source, options: { dark: false } };
  return { source: withPlantUmlTheme(source, look), options: plantUmlOptions(theme) };
}

let enginePromise: Promise<PlantUmlModule> | null = null;

/** Load a classic script once (it registers globals); `key` marks its tag. */
function loadScript(src: string, key: string): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    if (document.querySelector(`script[data-plantuml="${key}"]`)) { resolve(); return; }
    const s = document.createElement('script');
    s.src = src;
    s.dataset.plantuml = key;
    s.onload = () => resolve();
    s.onerror = () => { s.remove(); reject(new Error(`Failed to load ${key}`)); };
    document.head.appendChild(s);
  });
}

/**
 * Files the engine fetches on demand, by the name it asks for: !theme
 * definitions, <:emoji:> and <&icon> sprites, and the standard-library
 * bundles Kairo ships (see plantuml-stdlib/README.md). The engine would load
 * them by a URL relative to the page, where nothing is served.
 */
const SUPPORT_FILES: Record<string, () => Promise<{ default: string }>> = {
  'themes.js': () => import('@plantuml/core/themes.js?url'),
  'emoji.js': () => import('@plantuml/core/emoji.js?url'),
  'openiconic.js': () => import('@plantuml/core/openiconic.js?url'),
  'c4.min.js': () => import('./plantuml-stdlib/c4.min.js?url'),
};

/** Why an `!include <lib/…>` can't be served: only some libraries ship with the app. */
export function unsupportedFile(name: string): string {
  const lib = name.match(/^([\w-]+)\.min\.js$/)?.[1];
  return lib
    ? `The PlantUML library <${lib}/…> is not included in Kairo (C4 is).`
    : `PlantUML asked for ${name}, which Kairo does not provide.`;
}

/**
 * The engine's hook for its on-demand files (@plantuml/core GITHUB_INTEGRATION.md,
 * "Standard Library and Support Scripts"): answer every request, so it never
 * falls back to a script tag of its own.
 */
export function stdlibLoader(name: string, ok: () => void, fail: (message: string) => void): boolean {
  const file = SUPPORT_FILES[name];
  if (!file) {
    fail(unsupportedFile(name));
    return true;
  }
  file()
    .then((m) => loadScript(m.default, name))
    .then(ok, (e) => fail(e instanceof Error ? e.message : String(e)));
  return true;
}

async function loadEngine(): Promise<PlantUmlModule> {
  if (enginePromise) return enginePromise;
  enginePromise = (async () => {
    // 1. Load the Graphviz/Viz.js layout engine as a classic script.
    const vizUrl = (await import('@plantuml/core/viz-global.js?url')).default;
    await loadScript(vizUrl, 'viz-global.js').catch(() => {
      throw new Error('Failed to load the diagram layout engine.');
    });
    // 2. Serve the files the engine loads on demand.
    (globalThis as { PLANTUML_STDLIB_LOADER?: typeof stdlibLoader }).PLANTUML_STDLIB_LOADER = stdlibLoader;
    // 3. Import the engine module (ES module) from its own file, exactly as published. Bundled,
    //    the minifier broke its labelled loops ("Undefined label 'l'" in WebKit: no PlantUML
    //    diagram rendered in a release build, Kairo 0.20.0). It imports nothing of its own.
    const engineUrl = (await import('@plantuml/core/plantuml.js?url')).default;
    const mod = await import(/* @vite-ignore */ engineUrl);
    return mod as unknown as PlantUmlModule;
  })();
  return enginePromise;
}

/**
 * Split a PlantUML source into per-page sources at `newpage` directives.
 *
 * The engine renders only one page per call, so to page through a multi-page
 * diagram we render each segment separately. Leading declaration lines before
 * the first `newpage` (participants, skinparams, title, …) form a preamble that
 * PlantUML shares across all pages, so we prepend it to pages 2..N.
 *
 * Returns a single-element array (the original source) when there is no
 * `newpage`, so callers can treat everything uniformly.
 */
export function splitPlantUmlPages(source: string): string[] {
  const lines = source.split(/\r\n|\r|\n/);
  const newpageRe = /^\s*newpage\b/i;
  if (!lines.some((l) => newpageRe.test(l))) return [source];

  const startIdx = lines.findIndex((l) => /^\s*@start\w+/i.test(l));
  let endIdx = -1;
  for (let i = lines.length - 1; i >= 0; i--) {
    if (/^\s*@end\w+/i.test(lines[i])) { endIdx = i; break; }
  }
  if (startIdx === -1 || endIdx <= startIdx) return [source];

  const startLine = lines[startIdx];
  const endLine = lines[endIdx];
  const body = lines.slice(startIdx + 1, endIdx);

  const segments: string[][] = [[]];
  for (const line of body) {
    if (newpageRe.test(line)) segments.push([]);
    else segments[segments.length - 1].push(line);
  }
  if (segments.length <= 1) return [source];

  // Preamble: leading declaration/directive lines shared by every page.
  const declRe =
    /^\s*(participant|actor|boundary|control|entity|database|collections|queue|skinparam|title|header|footer|hide|show|autonumber|order|box|end\s*box|scale|mainframe|allow_?mixing|left to right|top to bottom|!|')/i;
  const preamble: string[] = [];
  for (const line of segments[0]) {
    if (line.trim() === '' || declRe.test(line)) preamble.push(line);
    else break;
  }

  return segments.map((seg, i) => {
    const pageLines = i === 0 ? seg : [...preamble, ...seg];
    return [startLine, ...pageLines, endLine].join('\n');
  });
}

/**
 * Renders run one at a time. The engine keeps state across a render, so two
 * overlapping calls (a .puml preview and a ```plantuml block in a markdown
 * preview, say) could leave one of them never calling back.
 */
let renderQueue: Promise<unknown> = Promise.resolve();

/**
 * Render PlantUML source text to an SVG string, light or dark (OCU-31). Rejects with the
 * engine's message.
 */
export function renderPlantUml(
  source: string,
  { theme = 'light' as DiagramTheme, look = '' } = {},
): Promise<string> {
  const run = renderQueue.then(() => renderNow(source, theme, look));
  renderQueue = run.catch(() => {});
  return run;
}

async function renderNow(source: string, theme: DiagramTheme, look: string): Promise<string> {
  const mod = await loadEngine();
  const req = plantUmlRequest(source, theme, look);
  return new Promise<string>((resolve, reject) => {
    try {
      mod.renderToString(
        req.source.split('\n'),
        (svg) => resolve(svg),
        (msg) => reject(new Error(msg || 'PlantUML render error')),
        req.options,
      );
    } catch (e) {
      reject(e instanceof Error ? e : new Error(String(e)));
    }
  });
}
