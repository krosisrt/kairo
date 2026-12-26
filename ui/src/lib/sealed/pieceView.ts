/**
 * A document's pieces in its view: only those that changed are put in anew, the ones on screen first,
 * and many of them in short slices. The others keep their nodes, and with them the selection.
 */
const SLICE = 8;

interface Shown {
  html: string;
  nodes: ChildNode[];
}

export class PieceView {
  private shown: Shown[] = [];
  private next: string[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** `changed`: after each slice that changed something; `whole`: nothing is left to do. */
  constructor(private view: HTMLElement, private changed: (whole: boolean) => void) {
    view.replaceChildren();
  }

  set(pieces: string[]): void {
    clearTimeout(this.timer);
    this.next = pieces;
    this.go();
  }

  stop(): void {
    clearTimeout(this.timer);
  }

  private go(): void {
    const end = performance.now() + SLICE;
    let did = false;
    let more = this.one();
    while (more) {
      did = true;
      if (performance.now() >= end) break;
      more = this.one();
    }
    if (more) this.timer = setTimeout(() => this.go());
    if (did || !more) this.changed(!more);
  }

  /** Bring one piece in line. False: they all are. */
  private one(): boolean {
    const { shown, next } = this;
    const same = (i: number, j: number) => shown[i].html === next[j];
    let from = 0;
    while (from < shown.length && from < next.length && same(from, from)) from++;
    let tail = 0;
    while (tail < shown.length - from && tail < next.length - from && same(shown.length - 1 - tail, next.length - 1 - tail)) tail++;
    const old = shown.length - tail - from;
    const wanted = next.length - tail - from;
    if (!old && !wanted) return false;
    if (old === wanted) {
      const at = this.nearest(from, from + old);
      this.put(at, 1, next[at]);
    } else if (!wanted) this.put(from, old);
    else this.put(from, old ? 1 : 0, next[from]);
    return true;
  }

  /** Of the changed pieces in [from, to), the first one that reaches into what is on screen. */
  private nearest(from: number, to: number): number {
    let first = -1;
    const top = this.view.scrollTop;
    for (let i = from; i < to; i++) {
      if (this.shown[i].html === this.next[i]) continue;
      if (first < 0) first = i;
      if (to - from < 3) break;
      const last = this.shown[i].nodes.filter((n) => n.nodeType === 1).pop() as HTMLElement | undefined;
      if (last && last.offsetTop + last.offsetHeight >= top) return i;
    }
    return first;
  }

  /** `count` pieces from `at` on make room for `html`. */
  private put(at: number, count: number, html?: string): void {
    const { shown, view } = this;
    const gone = shown.splice(at, count, ...(html === undefined ? [] : [{ html, nodes: [] as ChildNode[] }]));
    if (html !== undefined) {
      const box = view.ownerDocument.createElement('template');
      box.innerHTML = html;
      const nodes = [...box.content.childNodes];
      shown[at].nodes = nodes;
      const before = gone.flatMap((g) => g.nodes)[0] ?? shown.slice(at + 1).find((s) => s.nodes.length)?.nodes[0] ?? null;
      view.insertBefore(box.content, before);
    }
    for (const g of gone) for (const n of g.nodes) n.remove();
  }
}
