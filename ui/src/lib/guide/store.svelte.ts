/**
 * The guide's tab: one in a window, `kairo:guide/Kairo Guide`, opened beside the work. Whoever wants help
 * names a topic (guide/, `<!-- topic: … -->`); asked again, the same tab goes to the new one. The pages
 * themselves are loaded by the tab (components/guide/Guide.svelte).
 */
import { hasSession, tabs as sessions } from '$sessions/tabs.svelte';
import { documents } from '../documents.svelte';
import { fileKinds } from '../fileKind.svelte';
import { layout, type Tab } from '../layout.svelte';
import { isMarpDocument } from '../marpDetect';
import { isWorkbook, previewKind } from '../preview';
import { isRegexChecker } from '../regexcheck/store.svelte';

export const GUIDE_TAB = 'kairo:guide/Kairo Guide';
export const isGuide = (path: string | null | undefined): boolean => path === GUIDE_TAB;

/** A place in the guide: a topic, or a page and maybe a topic in it. `top`: how far it was scrolled when left. */
export interface GuidePlace { topic?: string; page?: string; top?: number }

const INDEX: GuidePlace = { topic: 'guide.index' };

class GuideState {
  at = $state.raw<GuidePlace>(INDEX);
  back = $state.raw<GuidePlace[]>([]);
  forward = $state.raw<GuidePlace[]>([]);
  /** Where the page is scrolled to, kept by the tab for Back. */
  top = 0;

  go(to: GuidePlace): void {
    this.back = [...this.back, { ...this.at, top: this.top }].slice(-50);
    this.forward = [];
    this.at = to;
  }

  goBack(): void {
    const to = this.back.at(-1);
    if (!to) return;
    this.back = this.back.slice(0, -1);
    this.forward = [...this.forward, { ...this.at, top: this.top }];
    this.at = to;
  }

  goForward(): void {
    const to = this.forward.at(-1);
    if (!to) return;
    this.forward = this.forward.slice(0, -1);
    this.back = [...this.back, { ...this.at, top: this.top }];
    this.at = to;
  }
}

export const guideState = new GuideState();

/** Show a topic: in the guide's tab where it is, else in a new one beside what is in front. */
export function openGuide(topic: string = 'guide.index'): void {
  for (const pane of layout.panes) {
    const tab = pane.tabs.find((t) => isGuide(t.path));
    if (!tab) continue;
    if (guideState.at.topic !== topic) guideState.go({ topic });
    else guideState.at = { topic }; // scrolled away from: there again
    layout.selectTab(pane.id, tab.id);
    return;
  }
  guideState.at = { topic };
  guideState.back = [];
  guideState.forward = [];
  if (layout.activeTab) layout.openBeside(GUIDE_TAB);
  else layout.openFile(GUIDE_TAB);
}

/** What Help Here opens for what is in front. */
export const HELP_TOPICS = {
  nothing: 'start.first-steps',
  markdown: 'markdown.preview',
  diagram: 'markdown.diagrams',
  slides: 'markdown.slides',
  log: 'logs.reading',
  table: 'tables.overview',
  excel: 'tables.excel',
  text: 'code.navigation',
  regex: 'tools.regex',
  terminal: 'terminals.overview',
  disconnected: 'terminals.disconnected',
  files: 'remote-files.overview',
  database: 'databases.overview',
  relations: 'databases.relations',
  /** The Library: beside a database, and beside a terminal. */
  queries: 'databases.queries',
  macros: 'macros.run',
  replay: 'session-logs.replay',
} as const;

/** The topic of the part of a tab that is shown, by the tab's id: set by the tab itself (Relations). */
export const partTopics = new Map<string, string>();

/** The topic for a tab; null: it is the guide itself. `at`: what has the keyboard; a part with a topic of its
 *  own names it in `data-help` (the Library). */
export function topicFor(tab: Tab | null | undefined, at?: Element | null): string | null {
  const own = at?.closest('[data-help]')?.getAttribute('data-help');
  if (own) return own;
  if (!tab) return HELP_TOPICS.nothing;
  const { session, path } = tab;
  if (session) {
    if (!hasSession(session.kind)) return partTopics.get(tab.id) ?? HELP_TOPICS[session.kind as 'files' | 'database' | 'replay'];
    const state = sessions.byId(tab.id)?.state;
    return state === 'disconnected' || state === 'failed' ? HELP_TOPICS.disconnected : HELP_TOPICS.terminal;
  }
  if (isGuide(path)) return null;
  if (isRegexChecker(path)) return HELP_TOPICS.regex;
  if (isWorkbook(path)) return HELP_TOPICS.excel;
  const text = documents.docs[path]?.text ?? '';
  const kind = previewKind(path, text);
  if (kind === 'markdown') return isMarpDocument(text) ? HELP_TOPICS.slides : HELP_TOPICS.markdown;
  if (kind) return kind === 'table' ? HELP_TOPICS.table : HELP_TOPICS.diagram;
  return fileKinds.of(path) === 'log' ? HELP_TOPICS.log : HELP_TOPICS.text;
}
