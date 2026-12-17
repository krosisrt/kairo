/**
 * What was searched for and replaced with, for ↑ / ↓ in the find bar's
 * fields. Kept in the window's storage, most recent last.
 */

const MAX = 50;

export class FindHistory {
  items: string[];

  constructor(private key: string | null, items: string[] = []) {
    this.items = items;
    if (key) {
      try {
        const raw = localStorage.getItem(key);
        const parsed: unknown = raw ? JSON.parse(raw) : null;
        if (Array.isArray(parsed)) this.items = parsed.filter((x): x is string => typeof x === 'string').slice(-MAX);
      } catch { /* unavailable or malformed: start empty */ }
    }
  }

  /** Remember `value` as the most recent entry (once). */
  push(value: string): void {
    if (!value.trim()) return;
    this.items = [...this.items.filter((x) => x !== value), value].slice(-MAX);
    if (!this.key) return;
    try { localStorage.setItem(this.key, JSON.stringify(this.items)); } catch { /* not essential */ }
  }
}

/**
 * Stepping through a history from a field: ↑ goes to older entries, ↓ back to
 * newer ones and finally to what was being typed before ↑.
 */
export class HistoryCursor {
  private index = -1;
  private draft = '';

  constructor(private history: FindHistory) {}

  /** The older entry to show, or null to leave the field as it is. */
  up(current: string): string | null {
    const items = this.history.items;
    if (this.index === -1) {
      if (!items.length) return null;
      this.draft = current;
      this.index = items.length;
      // Already showing the latest entry: go straight past it.
      if (items[items.length - 1] === current) this.index--;
    }
    if (this.index <= 0) return null;
    this.index--;
    return items[this.index];
  }

  /** The newer entry to show (or the draft), or null to leave the field as it is. */
  down(): string | null {
    if (this.index === -1) return null;
    this.index++;
    if (this.index >= this.history.items.length) {
      this.index = -1;
      return this.draft;
    }
    return this.history.items[this.index];
  }

  /** The field was typed in: stop browsing. */
  reset(): void {
    this.index = -1;
  }
}

export const findHistory = new FindHistory('kairo-find-history');
export const replaceHistory = new FindHistory('kairo-replace-history');
