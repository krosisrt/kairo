/**
 * The search options (match case, whole word, regex), shared by the title-bar
 * search, the find bar and the highlighting in open documents — one setting,
 * so what the sidebar finds is what a document highlights. Remembered per
 * window.
 */
import { loadSearchOptions, saveSearchOptions, type SearchOptions } from './searchQuery';

const PRESERVE_KEY = 'kairo-preserve-case';
const NAMES_KEY = 'kairo-search-names';

function loadFlag(key: string): boolean {
  try { return localStorage.getItem(key) === '1'; } catch { return false; }
}

function saveFlag(key: string, on: boolean): void {
  try { localStorage.setItem(key, on ? '1' : '0'); } catch { /* not essential */ }
}

class SearchState {
  options = $state<SearchOptions>(loadSearchOptions());
  /** Replace keeps the case of the text it replaces (the AB toggle). */
  preserveCase = $state(loadFlag(PRESERVE_KEY));
  /** The title-bar search matches file names only (the Name toggle, ⌥⌘N). */
  namesOnly = $state(loadFlag(NAMES_KEY));

  toggle(key: keyof SearchOptions): void {
    this.options = { ...this.options, [key]: !this.options[key] };
    saveSearchOptions(this.options);
  }

  togglePreserveCase(): void {
    this.preserveCase = !this.preserveCase;
    saveFlag(PRESERVE_KEY, this.preserveCase);
  }

  toggleNamesOnly(): void {
    this.namesOnly = !this.namesOnly;
    saveFlag(NAMES_KEY, this.namesOnly);
  }
}

export const searchState = new SearchState();
