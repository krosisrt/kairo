/**
 * The labels as this window has them: read once, then kept up by the Rust side's `labels_changed`, which every
 * window hears after any change (src-tauri/src/labels.rs).
 */
import { listen } from '@tauri-apps/api/event';
import { countLabels, filesWith, tintLayer, withChanges, type Label, type LabelShow, type LabelsState } from './labels';
import { labelsState } from './tauri';

class LabelStore {
  /** The highest first. */
  list = $state.raw<Label[]>([]);
  files = $state.raw<ReadonlyMap<string, number[]>>(new Map());
  /** The labels the sidebar's tree is narrowed to: this window's own, not kept. */
  filter = $state.raw<number[]>([]);
  /** How much colour the windows show (Settings › Labels); App keeps it up. */
  show = $state<LabelShow>('page');
  /** Why there are none, if they can't be read. */
  error = $state('');

  private readonly byId = $derived(new Map(this.list.map((l) => [l.id, l])));
  /** What the filter leaves, or null without one. */
  readonly shown = $derived(this.filter.length ? filesWith(this.files, this.filter) : null);
  readonly counts = $derived(countLabels(this.files));

  /** A file's labels, the highest first. */
  of(path: string): Label[] {
    const ids = this.files.get(path);
    return ids ? ids.flatMap((id) => this.byId.get(id) ?? []) : [];
  }

  /** The label that gives a file its colour. */
  top(path: string): Label | undefined {
    const id = this.files.get(path)?.[0];
    return id === undefined ? undefined : this.byId.get(id);
  }

  /** The label whose colour a file's tab and page take; none when only dots are shown. */
  look(path: string): Label | undefined {
    return this.show === 'dots' ? undefined : this.top(path);
  }

  /** What is laid over a file's row in the sidebar, when whole rows take the colour. */
  row(path: string): string | null {
    return this.show === 'row' ? tintLayer(this.top(path)) : null;
  }

  /** Narrows the tree to a label's files; the same again ends it. `more`: along with those chosen already. */
  toggleFilter(id: number, more = false): void {
    const on = this.filter.includes(id);
    if (more) this.filter = on ? this.filter.filter((f) => f !== id) : [...this.filter, id];
    else this.filter = on && this.filter.length === 1 ? [] : [id];
  }

  private take(s: LabelsState, whole: boolean): void {
    this.list = s.labels;
    this.files = withChanges(whole ? new Map() : this.files, s.files);
    if (this.filter.some((id) => !s.labels.some((l) => l.id === id))) {
      this.filter = this.filter.filter((id) => s.labels.some((l) => l.id === id));
    }
  }

  /** Reads them and goes on listening. Returns what ends it. */
  async follow(): Promise<() => void> {
    // What changes while they are read is told before the answer comes, and may be in it or not: read again then.
    let loaded = false;
    let again = false;
    const stop = await listen<LabelsState>('labels_changed', ({ payload }) => {
      if (loaded) this.take(payload, false);
      else again = true;
    });
    try {
      let s: LabelsState;
      do {
        again = false;
        s = await labelsState();
      } while (again);
      this.take(s, true);
      this.error = '';
    } catch (e) {
      this.error = String(e);
    }
    loaded = true;
    return stop;
  }
}

export const labels = new LabelStore();
