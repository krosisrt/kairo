/**
 * The themes a diagram can be drawn in, light and dark, per engine (OCU-31; owner, 2026-12-13:
 * "we can also have multiple themes with a selector"). Settings › Appearance › Colours picks one
 * for each; lib/diagramTheme.svelte.ts decides which of the two a view shows.
 *
 * A diagram that names its own theme (Mermaid front matter or an init directive, PlantUML's
 * `!theme`) is drawn as written, on a card of its theme's appearance (`ownAppearance`).
 */
import type { Appearance } from '@krosis/theme-kit';

/** The card a diagram is drawn on, and the ink of the chrome around it (zoom bar). */
export const DIAGRAM_CARD: Record<Appearance, { card: string; ink: string }> = {
  light: { card: '#ffffff', ink: '#1c1c1e' },
  dark: { card: '#1e1f22', ink: '#e4e4e8' },
};

/** A card's colours as inline custom properties. */
export const cardStyle = (a: Appearance): string =>
  `--diagram-card: ${DIAGRAM_CARD[a].card}; --diagram-ink: ${DIAGRAM_CARD[a].ink}`;

export interface DiagramLook {
  id: string;
  label: string;
}

/**
 * Mermaid ships five themes, and only one is dark; "Neutral dark" is Kairo's, Mermaid's `base`
 * theme with a grey palette (`MERMAID_NEUTRAL_DARK`), like PlantUML's dark mode.
 */
export const MERMAID_LOOKS: Record<Appearance, readonly DiagramLook[]> = {
  light: [
    { id: 'default', label: 'Default' },
    { id: 'neutral', label: 'Neutral' },
    { id: 'forest', label: 'Forest' },
    { id: 'base', label: 'Base' },
  ],
  dark: [
    { id: 'dark', label: 'Dark' },
    { id: 'neutral-dark', label: 'Neutral dark' },
  ],
};

/**
 * PlantUML: its own drawing ('') or one of the themes the engine ships (`!theme`). Dark: the
 * engine's dark mode, or a theme made for a dark background that reads well there; chosen by a
 * side-by-side look (2026-12-13: black-knight lost its arrows, reddress painted a grey slab;
 * in light, spacelab lost its message labels).
 */
export const PLANTUML_LOOKS: Record<Appearance, readonly DiagramLook[]> = {
  light: [
    { id: '', label: 'Standard' },
    { id: 'plain', label: 'Plain' },
    { id: 'materia', label: 'Materia' },
    { id: 'cerulean', label: 'Cerulean' },
    { id: 'sketchy-outline', label: 'Sketchy' },
  ],
  dark: [
    { id: '', label: 'Dark mode' },
    { id: 'cyborg', label: 'Cyborg' },
    { id: 'superhero', label: 'Superhero' },
  ],
};

export interface DiagramLooks {
  mermaidLight: string;
  mermaidDark: string;
  plantumlLight: string;
  plantumlDark: string;
}

export const DEFAULT_DIAGRAM_LOOKS: DiagramLooks = {
  mermaidLight: 'default',
  mermaidDark: 'dark',
  plantumlLight: '',
  plantumlDark: '',
};

/** Stored looks, each one known, else the default. */
export function diagramLooksFrom(v: unknown): DiagramLooks {
  const o = (v && typeof v === 'object' ? v : {}) as Record<string, unknown>;
  const pick = (key: keyof DiagramLooks, list: readonly DiagramLook[]) =>
    list.some((l) => l.id === o[key]) ? (o[key] as string) : DEFAULT_DIAGRAM_LOOKS[key];
  return {
    mermaidLight: pick('mermaidLight', MERMAID_LOOKS.light),
    mermaidDark: pick('mermaidDark', MERMAID_LOOKS.dark),
    plantumlLight: pick('plantumlLight', PLANTUML_LOOKS.light),
    plantumlDark: pick('plantumlDark', PLANTUML_LOOKS.dark),
  };
}

/** The look for one engine in one appearance. */
export function lookFor(looks: DiagramLooks, lang: 'mermaid' | 'plantuml', theme: Appearance): string {
  if (lang === 'mermaid') return theme === 'dark' ? looks.mermaidDark : looks.mermaidLight;
  return theme === 'dark' ? looks.plantumlDark : looks.plantumlLight;
}

/** Kairo's "Neutral dark" for Mermaid: greys, light lines and text, on the dark card. */
export const MERMAID_NEUTRAL_DARK = {
  darkMode: true,
  background: '#1e1f22',
  primaryColor: '#2c2e33',
  primaryTextColor: '#e4e4e8',
  primaryBorderColor: '#a0a0a8',
  secondaryColor: '#34363c',
  tertiaryColor: '#26282d',
  lineColor: '#c4c4ca',
  textColor: '#e4e4e8',
  mainBkg: '#2c2e33',
  nodeBorder: '#a0a0a8',
  clusterBkg: '#26282d',
  clusterBorder: '#6e6e76',
  edgeLabelBackground: '#1e1f22',
  noteBkgColor: '#4a4536',
  noteTextColor: '#f0ead8',
  noteBorderColor: '#8a8064',
  actorBkg: '#2c2e33',
  actorBorder: '#a0a0a8',
  actorTextColor: '#e4e4e8',
  signalColor: '#c4c4ca',
  signalTextColor: '#e4e4e8',
  labelBoxBkgColor: '#2c2e33',
  labelBoxBorderColor: '#a0a0a8',
  labelTextColor: '#e4e4e8',
  loopTextColor: '#e4e4e8',
  activationBkgColor: '#3a3c42',
  activationBorderColor: '#a0a0a8',
} as const;

/** PlantUML themes made for a dark background (the engine ships them; see themes.js). */
const DARK_PLANTUML_THEMES = new Set([
  'black-knight', 'crt-amber', 'crt-green', 'cyborg', 'cyborg-outline', 'hacker', 'reddress-darkblue',
  'reddress-darkgreen', 'reddress-darkorange', 'reddress-darkred', 'superhero', 'superhero-outline',
]);

// A front-matter block at the very start (Mermaid reads it only there).
const FRONT_MATTER = /^-{3}[ \t]*\r?\n([\s\S]*?)\r?\n-{3}[ \t]*(?:\r?\n|$)/;
const INIT_THEME = /%%\{\s*init\s*:[\s\S]*?['"]theme['"]\s*:\s*['"]([\w-]+)['"]/;
const PUML_THEME = /^[ \t]*!theme[ \t]+([\w-]+)/m;

/** The theme a diagram names itself, if it does. */
export function ownTheme(lang: 'mermaid' | 'plantuml', code: string): string | null {
  if (lang === 'plantuml') return code.match(PUML_THEME)?.[1] ?? null;
  const fm = code.match(FRONT_MATTER)?.[1];
  const inFm = fm?.match(/^[ \t]*theme[ \t]*:[ \t]*['"]?([\w-]+)/m)?.[1];
  return code.match(INIT_THEME)?.[1] ?? inFm ?? null;
}

/** The appearance of a diagram that names its own theme: its card follows it. */
export function ownAppearance(lang: 'mermaid' | 'plantuml', code: string): Appearance | null {
  const t = ownTheme(lang, code);
  if (!t) return null;
  if (lang === 'mermaid') return t === 'dark' ? 'dark' : 'light';
  return DARK_PLANTUML_THEMES.has(t) ? 'dark' : 'light';
}

/**
 * PlantUML source in a look: `!theme` after the `@start…` line, unless the diagram names its own.
 */
export function withPlantUmlTheme(source: string, look: string): string {
  if (!look || PUML_THEME.test(source)) return source;
  const m = source.match(/^[ \t]*@start\w*[^\n]*\n/m);
  if (!m || m.index === undefined) return source;
  const at = m.index + m[0].length;
  return `${source.slice(0, at)}!theme ${look}\n${source.slice(at)}`;
}
