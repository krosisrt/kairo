<script lang="ts">
  /**
   * Scrolls the grid as a user would, and faster, and reports to the harness (`bench` message
   * handler): how long between two frames, how long the grid's own work took in each, and how many
   * rows the view had reached before the grid drew them (blank for a moment).
   */
  import { onMount, tick } from 'svelte';
  import ResultGrid from '$sessions/ResultGrid.svelte';
  import { fitText, ROW, type Column, type Value } from '$sessions/resultGrid';

  const TYPES: [string, boolean][] = [['int8', true], ['text', false], ['numeric', true], ['timestamptz', false], ['uuid', false], ['bool', false], ['jsonb', false], ['text', false], ['float8', true], ['inet', false]];
  const WORDS = 'waiting shipped Ines Moreau Tomas Lind Asha Rao Karl Weiss Lucia Conti returned address café naïve Zürich 東京'.split(' ');
  function make(count: number, wide: number): { columns: Column[]; rows: Value[][] } {
    const columns = Array.from({ length: wide }, (_, i) => ({ name: `${['id', 'customer', 'total', 'created_at', 'ref', 'paid', 'data', 'note', 'ratio', 'addr'][i % 10]}_${i}`, typeName: TYPES[i % 10][0], numeric: TYPES[i % 10][1] }));
    const value = (r: number, c: number): Value => {
      const k = (r * 7919 + c * 104729) % 1000003;
      if (k % 17 === 0) return null;
      switch (c % 10) {
        case 0: return String(48213 + r);
        case 2: return (k / 100).toFixed(2);
        case 3: return `2026-12-${String(1 + (k % 28)).padStart(2, '0')} ${String(k % 24).padStart(2, '0')}:${String(k % 60).padStart(2, '0')}:12.${String(k).padStart(6, '0')}+00`;
        case 4: return `${k.toString(16).padStart(8, '0')}-5b1c-4e0f-9a51-${(k * 31).toString(16).padStart(12, '0')}`;
        case 5: return k % 2 ? 't' : 'f';
        case 6: return `{"sku": "A-${k}", "qty": ${k % 9}, "tags": ["${WORDS[k % WORDS.length]}", "${WORDS[(k >> 3) % WORDS.length]}"], "note": "line one\nline two"}`;
        case 8: return String(k / 7);
        case 9: return `192.0.2.${k % 256}`;
        default: return Array.from({ length: 1 + (k % 9) }, (_, i) => WORDS[(k + i * 5) % WORDS.length]).join(' ');
      }
    };
    return { columns, rows: Array.from({ length: count }, (_, r) => Array.from({ length: wide }, (_, c) => value(r, c))) };
  }

  let columns = $state.raw<Column[]>([]);
  let rows = $state.raw<Value[][]>([]);
  /** The control: the same text on a plain page, all of it there, no code of ours while it scrolls. */
  let plain = $state(false);
  const say = (what: string, data: unknown = null) => {
    const w = window as unknown as { webkit?: { messageHandlers?: { bench?: { postMessage(s: string): void } } } };
    const text = JSON.stringify({ what, data });
    if (w.webkit?.messageHandlers?.bench) w.webkit.messageHandlers.bench.postMessage(text);
    else console.log(text);
  };
  const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
  const sum = (v: number[]) => {
    const s = [...v].sort((a, b) => a - b);
    const q = (p: number) => Math.round((s[Math.min(s.length - 1, Math.floor(s.length * p))] ?? 0) * 10) / 10;
    return { p50: q(0.5), p95: q(0.95), max: q(1) };
  };

  /** Runs `step` once a frame, `count` times (or for `ms`), and measures. */
  async function measure(name: string, step: ((i: number, g: HTMLElement) => void) | null, count: number, ms = 0) {
    const g = document.querySelector<HTMLElement>(plain ? '.plain' : '.result-grid')!;
    const [gaps, work]: number[][] = [[], []];
    let began = 0;
    let uncovered = 0;
    let scrolls = 0;
    // First of all listeners: the page as it was when the view had moved already.
    const seen = () => {
      if (!began) began = performance.now();
      scrolls++;
      if (plain) return;
      const drawn = [...g.querySelectorAll<HTMLElement>('.tr')].map((t) => parseFloat(t.style.top) / ROW);
      const [lo, hi] = [Math.min(...drawn), Math.max(...drawn)];
      const [a, b] = [Math.floor(g.scrollTop / ROW), Math.min(rows.length - 1, Math.floor((g.scrollTop + g.clientHeight - ROW) / ROW))];
      uncovered = Math.max(uncovered, Math.min(b - a, Math.max(0, lo - a, b - hi)));
    };
    window.addEventListener('scroll', seen, true);
    let last = await frame();
    const end = performance.now() + ms;
    for (let i = 0; ms ? performance.now() < end : i < count; i++) {
      step?.(i, g);
      const t = await frame();
      if (began) {
        g.getBoundingClientRect();
        void g.scrollHeight;
        work.push(performance.now() - began);
        began = 0;
      }
      gaps.push(t - last);
      last = t;
    }
    window.removeEventListener('scroll', seen, true);
    const slow = gaps.filter((x) => x > 25).length;
    say('phase', { name, frames: gaps.length, scrolls, gap: sum(gaps), over25ms: `${Math.round((1000 * slow) / gaps.length) / 10}%`, work: sum(work), uncovered });
  }

  async function run(count: number, wide: number) {
    const made = make(count, wide);
    await frame();
    const t = performance.now();
    ({ columns, rows } = made);
    await tick();
    await frame();
    await frame();
    say('phase', { name: `${count} x ${wide}: shown`, ms: Math.round(performance.now() - t), cells: document.querySelectorAll('.td').length });
    const g = document.querySelector<HTMLElement>('.result-grid')!;
    const p = `${count} x ${wide}: `;
    await measure(p + 'down, 120 px a frame', (_, g) => (g.scrollTop += 120), 120);
    await measure(p + 'sideways, 60 px a frame', (i, g) => (g.scrollLeft += i < 60 ? 60 : -60), 120);
    if (wide > 30) return;
    await measure(p + 'down, 2000 px a frame', (_, g) => (g.scrollTop += 2000), 60);
    await measure(p + 'thumb dragged', (i, g) => (g.scrollTop = ((i * 37) % 100) * 0.01 * (g.scrollHeight - g.clientHeight)), 60);
    g.scrollTop = 0;
    g.scrollLeft = 0;
    await frame();
    say('wheel');
    await measure(p + 'wheel', null, 0, 3000);
    say('wheel-end');
  }

  onMount(async () => {
    const q = new URLSearchParams(location.search);
    await document.fonts.ready;
    say('start', { agent: navigator.userAgent, view: `${innerWidth} x ${innerHeight} @${devicePixelRatio}` });
    if (q.has('look')) {
      ({ columns, rows } = make(10_000, 30));
      return;
    }
    await new Promise((r) => setTimeout(r, 1000));
    ({ columns, rows } = make(800, 12));
    plain = true;
    await tick();
    await frame();
    await measure('nothing moving', null, 60);
    await measure('a plain page of the same text: down, 120 px a frame', (_, g) => (g.scrollTop += 120), 120);
    say('wheel');
    await measure('a plain page of the same text: wheel', null, 0, 3000);
    say('wheel-end');
    plain = false;
    await tick();
    await run(10_000, 30);
    await run(10_000, 200);
    say('done');
  });
</script>

<div class="page">
  {#if plain}
    <div class="plain">
      {#each rows as row, r (r)}
        <div class="line">{#each row as v, c (c)}<span>{v === null ? 'null' : fitText(v, 135, 7.3, () => 0)}</span>{/each}</div>
      {/each}
    </div>
  {:else}
    <ResultGrid {columns} {rows} />
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .plain {
    flex: 1;
    overflow: auto;
    background: var(--bg-code);
    font: 12px/21px var(--font-mono);
  }
  .line {
    display: flex;
    height: 22px;
  }
  .line span {
    flex: 0 0 160px;
    padding: 0 12px;
    border-right: 1px solid var(--border-divider);
    border-bottom: 1px solid var(--border-divider);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
