<script lang="ts">
  /**
   * A query tab (SKEIN-68, docs/postgres/PROPOSAL.md; mockup docs/mockups/Postgres.html): an SQL
   * editor over the results, on a database host's own connection. It only reads until it is
   * unlocked, and is locked again by every new connection; on a host marked with a warning a change
   * then waits for Commit. It connects when first shown. Nothing runs by itself: not on opening, not from the history, not on loading a
   * saved query (`queries.ts`), and not after a lost connection. What the database is stays in the core: this file names no kind of it.
   * Each query of the text has its own Run button and keeps its own result (OCU-95, `results.ts`).
   * On the left, what the database holds; a table chosen there takes the editor's place
   * (`TableView.svelte`) until Query brings it back as it was.
   * Placed as a Files tab is, by its pane's rect under the tab row.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { heightMotion } from '@krosis/theme-kit/svelte';
  import { flushSync, onDestroy, onMount, tick, untrack } from 'svelte';
  import type { DbObject, Schema } from './browse';
  import { HELP_TOPICS, partTopics } from '$lib/guide/store.svelte';
  import { customSchemes } from '$lib/customSchemes.svelte';
  import type { DiagramLooks } from '$lib/diagramLooks';
  import { layout } from '$lib/layout.svelte';
  import { errorMessage } from '$lib/tauri';
  import { asDbError, changedText, dropText, errorText, leftOut, LIMIT, lostText, oneLine, rowsText, took, waitingText, type About, type Checked, type DbError, type Rows, type Written } from './databases';
  import { confirmAction } from './dialog';
  import { hosts, type PgParams, type SqliteParams } from './hosts.svelte';
  import BarButton from './BarButton.svelte';
  import Icon from './Icon.svelte';
  import { showKeys } from './macros';
  import { platform } from './platform';
  import { appearance } from './interface.svelte';
  import { NameBook, namesFor, type Names } from './names';
  import ObjectList from './ObjectList.svelte';
  import PaneMenu from './PaneMenu.svelte';
  import QueryHistory from './QueryHistory.svelte';
  import RelationsView from './RelationsView.svelte';
  import { action, applies, isSaved, useQuery, withWord, type Saved, type Way } from './queries';
  import { queries } from './queries.svelte';
  import RecordRows from './RecordRows.svelte';
  import { AS_IT_CAME, canShape, listed, MOST_VALUES, toCount, toShape, type Listed, type Shape, type Shaped } from './shape';
  import { attach, gaveText, inOrder, keep, moved, placeText, saidText, type Kept, type Moves, type Outcome } from './results';
  import type { SqlEditor, TextSize } from './sqlEditor';
  import type { Link } from './sqlLink';
  import { placeOf, putBelow, type Piece } from './sqlPut';
  import { bind, offsetOf, statements, wordFrom, type Bound, type Span } from './sqlText';
  import TableView from './TableView.svelte';
  import { whyNotKept } from './tabInfo';
  import type { Tab } from './tabs.svelte';
  import { resolveTerminal } from './theme';

  let {
    tab,
    active,
    shown,
    rect,
    inset = 0,
    foot = 0,
    framed,
    mod,
    copy,
    onfocused,
    showBar,
    listOpen,
    onlist,
    onquery,
    onsaveas,
    askvalues,
    looks,
    onnotone,
    textSize,
  }: {
    tab: Tab;
    active: boolean;
    shown: boolean;
    rect: { x: number; y: number; w: number; h: number } | null;
    inset?: number;
    /** Pixels at the bottom left to the pane's status bar. */
    foot?: number;
    framed: boolean;
    mod: string;
    copy: (text: string) => void;
    onfocused: () => void;
    /** The Library is open for this tab. */
    /** The bar of saved queries under it (the title bar's ⚡ shows and hides it for every database). */
    showBar: boolean;
    listOpen: boolean;
    onlist: () => void;
    /** A query chosen on the bar; the app opens a new tab for it when asked to. */
    onquery: (q: Saved, way: Way) => void;
    /** Asks for a new query's name and settings; its file once saved, else null. */
    onsaveas: (sql: string, host: string) => Promise<string | null>;
    /** Asks for the values of a query about to run; null when the user leaves. */
    /** The diagrams' themes, for the relations. */
    looks: DiagramLooks;
    askvalues: (name: string, database: string, labels: string[], fallbacks: Record<string, string>, last: Record<string, Given>) => Promise<Record<string, Given> | null>;
    /** The file is no database: the app shows it as a file. */
    onnotone: () => void;
    /** The editor's text. */
    textSize: TextSize;
  } = $props();
  const os = platform(navigator.userAgent);

  type Given = { text: string; none: boolean };

  /** What it is on: a saved host, or a SQLite file opened by itself (docs/one-app/PLAN.md §9). */
  const of = $derived(tab.file ? { file: tab.file } : { host: tab.target ?? '' });
  /** Its name to the saved queries, and in words. */
  const database = $derived(tab.file ?? tab.target ?? '');
  const host = $derived(database.slice(tab.file ? database.lastIndexOf('/') + 1 : 0));
  let root: HTMLElement;
  let editorBox: HTMLElement;
  let editor: SqlEditor | undefined = $state.raw();
  let gone = false;

  // ----- The connection -----

  /** The connection's number in the core, while there is one (a lost one too, until closed). */
  let conn: number | null = null;
  let phase = $state<'closed' | 'opening' | 'open' | 'lost'>('closed');
  let about = $state.raw<About | null>(null);
  /** Why it did not open, or how it was lost. */
  let trouble = $state('');
  let lostAt = $state('');
  /** What became of a change when it was lost. */
  let lostChange = $state<string | null>(null);
  /** Something the core could not keep (the keychain refused). */
  let note = $state('');

  /** The opening under way: a query to be run waits for it. */
  let opened: Promise<void> = Promise.resolve();
  function open() {
    if (phase !== 'opening' && phase !== 'open') opened = connect();
    return opened;
  }
  async function connect() {
    phase = 'opening';
    trouble = note = '';
    // Every connection starts locked.
    unlocked = false;
    if (pending) amend(pending.id, { rows: null, source: null, did: 'This change was not committed.' });
    pending = null;
    const old = conn;
    conn = null;
    // What the old one was asked and has not answered ends here: it may never answer.
    for (const leave of [...asked]) leave({ kind: 'stopped' });
    try {
      if (old !== null) await invoke('db_close', { id: old, again: true });
      const o = await invoke<{ id: number; about: About; note: string | null }>('db_open', { ...of });
      if (gone) return void invoke('db_close', { id: o.id });
      conn = o.id;
      about = o.about;
      session = o.id;
      book.clear();
      note = o.note ?? '';
      phase = 'open';
      editor?.dialect(o.about.dialect);
      changed();
      // A query loaded meanwhile was not checked yet.
      if (ready && ready.state === 'offline' && ready.text === doc) void check();
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'notDatabase') return onnotone();
      trouble = errorText(error);
      phase = 'closed';
    }
  }

  /** What waits for an answer, to be let go when the tab leaves its connection. */
  const asked = new Set<(e: DbError) => void>();
  /** `invoke`, which ends as stopped once the tab has left the connection it asks. */
  function call<T>(command: string, args: Record<string, unknown>): Promise<T> {
    return new Promise<T>((ok, no) => {
      asked.add(no);
      void invoke<T>(command, args).then(ok, no).finally(() => asked.delete(no));
    });
  }

  /** The icon in the bar and the tab's menu: a new connection, whatever the old one is thought to be. */
  export async function reconnect() {
    if (!mayReconnect) return;
    began = true;
    const lose = phase === 'open' ? dropText({ saving: settling, waiting: !!pending, writing: !!running?.writes, exporting }) : null;
    if (lose && !(await confirmAction(`${again} ${host}?`, lose, again))) return;
    if (gone || !mayReconnect) return;
    opened = connect();
    return opened;
  }
  const again = $derived(tab.file ? 'Open Again' : 'Reconnect');
  /** Its entry in the tab's menu. */
  export function reconnectEntry() {
    return { label: again, enabled: mayReconnect, action: () => void reconnect() };
  }

  /** `unknown`: something was being committed just then. */
  function lost(why: string, unknown = false) {
    if (phase !== 'open') return;
    phase = 'lost';
    lostChange = lostText({ unlocked, waiting: !!pending, writing: !!running?.writes, unknown });
    // The rows it gave are not in the database, and nothing is said to be changed.
    if (pending) amend(pending.id, { rows: null, source: null, unsure: unknown, did: unknown ? 'It is not known whether this change was saved.' : 'This change was not committed.' });
    unlocked = false;
    pending = null;
    trouble = why;
    lostAt = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  // ----- What the database holds -----

  /** The connection the list is of; 0: none yet. */
  let session = $state(0);
  /** A question of the list, a table or the editor's names, to this tab's connection. */
  async function ask<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
    const id = conn;
    if (id === null) throw { kind: 'other', message: 'there is no connection' } satisfies DbError;
    try {
      return await call<T>(command, { id, ...args });
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended' && conn === id) lost(error.message);
      throw error;
    }
  }
  const book = new NameBook({
    names: (schema, prefix) => ask<Names | null>('db_names', { schema, prefix }),
    columns: (table) => ask<Names | null>('db_columns', { table }),
  });

  /** The table chosen, and whether it or the editor is shown. */
  let object = $state.raw<DbObject | null>(null);
  let mode = $state<'query' | 'rows' | 'structure' | 'relations'>('query');
  /** The table's own side, kept while the editor is shown. */
  let side = $state<'rows' | 'structure' | 'relations'>('rows');
  /** What the table itself shows, kept while its relations are. */
  let tableSide = $state<'rows' | 'structure'>('rows');
  let tableView: TableView | undefined = $state();
  /** Its rows are being read. */
  let paging = $state(false);
  let tableWords = $state<string | null>(null);
  let relationsView: RelationsView | undefined = $state();
  /** The relations were looked at: their drawing is kept from then on. */
  let related = $state(false);
  let relationsDrawn = $state(false);
  let relationsWords = $state<string | null>(null);
  /** The schema whose relations are drawn without a table: the one a bare name is made in. */
  let firstSchema = $state<string | null>(null);
  const schemaShown = $derived(object?.schema ?? firstSchema);
  $effect(() => {
    if (mode !== 'relations' || schemaShown || phase !== 'open' || running || pending || exporting) return;
    untrack(() =>
      ask<Schema[]>('db_schemas')
        .then((all) => (firstSchema = (all.find((s) => s.first) ?? all[0])?.name ?? null))
        .catch(() => {}),
    );
  });
  function openObject(o: DbObject) {
    if (object?.schema !== o.schema || object.name !== o.name) object = o;
    if (side === 'relations') relationsView?.showAround();
    if (mode === 'query') mode = side;
  }
  function showTable(what: 'rows' | 'structure' | 'relations') {
    // Rows still being read would keep the connection from the relations.
    if (what === 'relations' && paging) void tableView?.stop();
    mode = side = what;
    if (what === 'relations') related = true;
    else tableSide = what;
  }
  /** Back to the editor, on the page at once: hidden, it could not take the keys. */
  function showQuery() {
    if (mode === 'query') return;
    // Rows still being read would keep the connection from the editor.
    if (paging) void tableView?.stop();
    mode = 'query';
    flushSync();
  }

  const LIST = 'skein.sqlList';
  const LIST_WIDTH = 'skein.sqlListWidth';
  /** The schemas open in the list; it is not on the page while it is hidden. */
  let openSchemas = $state.raw<string[] | null>(null);
  function stored(key: string): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }
  function store(key: string, value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {
      /* a convenience only */
    }
  }
  // One row read as a record, beside the rows (OCU-105).
  const RECORD = 'skein.sqlRecord';
  let recordShown = $state(stored(RECORD) === 'on');
  let tableHasRows = $state(false);
  function toggleRecord() {
    recordShown = !recordShown;
    store(RECORD, recordShown ? 'on' : 'off');
  }
  /** The row a foreign key points to, in its table. */
  function followKey(to: DbObject, filter: string) {
    tableView?.openWith(filter);
    object = { ...to };
  }
  let holdsShown = $state(stored(LIST) !== 'off');
  let holdsWidth = $state(Number(stored(LIST_WIDTH)) || 200);
  function toggleHolds() {
    holdsShown = !holdsShown;
    store(LIST, holdsShown ? 'on' : 'off');
  }
  function widen(w: number, keep = false) {
    holdsWidth = Math.round(Math.max(140, Math.min(w, 420, (root?.clientWidth ?? 900) - 240)));
    if (keep) store(LIST_WIDTH, String(holdsWidth));
  }
  function dragWidth(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const grip = e.currentTarget as HTMLElement;
    const [x, w] = [e.clientX, holdsWidth];
    grip.setPointerCapture(e.pointerId);
    const go = (m: PointerEvent) => widen(w + m.clientX - x);
    grip.addEventListener('pointermove', go);
    grip.addEventListener(
      'lostpointercapture',
      () => {
        grip.removeEventListener('pointermove', go);
        widen(holdsWidth, true);
      },
      { once: true },
    );
  }

  // Restored tabs connect when looked at, not all at once.
  let began = false;
  function begin() {
    if (began) return;
    began = true;
    void open();
  }
  $effect(() => {
    if (shown) untrack(begin);
  });

  // A connection that ends while nothing runs is noticed here; one that ends under a statement
  // is that statement's answer.
  $effect(() => {
    if (phase !== 'open') return;
    const timer = setInterval(async () => {
      const id = conn;
      if (id === null || running || paging || settling) return;
      const why = await invoke<string | null>('db_ended', { id }).catch(() => null);
      if (why && conn === id && !running) lost(why);
    }, 3000);
    return () => clearInterval(timer);
  });

  // F1 in Relations opens their own part of the guide.
  $effect(() => {
    const id = tab.id;
    if (mode !== 'relations') return;
    partTopics.set(id, HELP_TOPICS.relations);
    return () => void partTopics.delete(id);
  });
  onDestroy(() => {
    gone = true;
    editor?.destroy();
    // A statement still running is stopped by it.
    if (conn !== null) void invoke('db_close', { id: conn }).catch(() => {});
  });

  // ----- Running -----

  let running = $state<{ since: number; stopping: boolean; /** It may change data. */ writes?: boolean; /** The query's place. */ at?: Span | null; /** Rows an export has written. */ exported?: number } | null>(null);
  let now = $state(0);
  /** This tab may change data. The core has its own word on it. */
  let unlocked = $state(false);
  /** A change that waits for Commit, and when its time is up. */
  let pending = $state.raw<{ changed: number | null; until: number; /** Its result. */ id: number } | null>(null);
  /** Commit or Roll Back is under way. */
  let settling = $state(false);
  /** An export that is done, in words. */
  let written = $state('');
  /** A file is being chosen or written. */
  let exporting = $state(false);
  /** What each query gave, and the one looked at. */
  let kept = $state.raw<Kept[]>([]);
  let looked = $state<number | null>(null);
  /** The queries in the text. */
  let count = $state(0);
  /** Another result was chosen while a query runs: the new one does not take its place. */
  let aside = $state(false);
  /** A mistake found before anything ran, and the text it was found in. */
  let mistake = $state.raw<{ error: DbError; at: Span | null; text: string } | null>(null);
  /** A loaded query, and whether the database has read it. Nothing has run. */
  let ready = $state.raw<{ text: string; name?: string; state: 'offline' | 'checking' | 'checked' | 'several' } | null>(null);
  /** The result on screen. */
  const shownResult = $derived(ready || mistake ? null : (kept.find((k) => k.id === looked) ?? null));
  const outcome = $derived(shownResult?.run ?? null);
  function amend(id: number, run: Partial<Outcome>) {
    kept = kept.map((k) => (k.id === id ? { ...k, run: { ...k.run, ...run } } : k));
  }
  function look(id: number) {
    if (running) aside = true;
    looked = id;
    ready = mistake = null;
    const k = kept.find((x) => x.id === id);
    const at = k?.at && !k.older && k.run.failure?.at;
    editor?.mark(at ? { from: k.at!.from + at.from, to: k.at!.from + at.to } : null);
  }
  function closeResult(id: number) {
    const all = inOrder(kept);
    const n = all.findIndex((k) => k.id === id);
    kept = kept.filter((k) => k.id !== id);
    if (looked === id) looked = (all[n + 1] ?? all[n - 1])?.id ?? null;
  }
  /** Not while it connects, nor while an export's file is being chosen. */
  const mayReconnect = $derived(phase !== 'opening' && !(exporting && !running));
  /** The connection is taken: nothing else can be asked of it. */
  const busy = $derived(!!running || paging || !!pending || exporting);
  /** A quick statement does not flash its clock. */
  const slow = $derived(!!running && now - running.since >= 300);
  /** The result's place says that a query runs, unless another result is looked at. */
  const waits = $derived(slow && !!running && 'at' in running && !aside);
  /** There is a row to show: the button does nothing otherwise. */
  const canRecord = $derived(mode === 'query' ? !waits && !!outcome?.rows?.rows.length : mode === 'rows' && tableHasRows);
  const runningFor = $derived(running ? took(Math.max(1, Math.floor((now - running.since) / 1000)) * 1000).replace('.0', '') : '');

  $effect(() => {
    if (!running) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });

  /** The Run button and ⌘Enter. */
  async function run() {
    const what = editor?.chosen();
    if (what) await send(what, unlocked ? 'write' : 'read');
  }

  /** Runs a statement. `read` and `direct` go by `db_read`, which only reads whatever this tab may
   *  do, and a saved query run directly never goes another way (PROPOSAL.md §10). `outside`: not in
   *  a transaction, as the user has just agreed. */
  async function send(what: Span & { text: string }, how: 'read' | 'direct' | 'write' | 'outside') {
    if (phase !== 'open' || conn === null || running || paging || pending || exporting || !editor) return;
    const b = bind(what.text, about?.dialect ?? null);
    if (b.problem) return wrong(b.problem, what.from);
    const empty = b.labels.find((l) => !given[l]?.none && !given[l]?.text && !b.fallbacks[l]);
    if (empty !== undefined) {
      await tick();
      root.querySelectorAll<HTMLInputElement>('.values input')[b.labels.indexOf(empty)]?.focus();
      return;
    }
    const values = b.labels.map((l) => (given[l].none ? null : given[l].text || b.fallbacks[l]));
    const id = conn;
    const since = Date.now();
    const writes = how === 'write' || how === 'outside';
    running = { since, stopping: false, writes, at: { from: what.from, to: what.to } };
    const part = !editor.statements().some((s) => s.from === what.from && s.to === what.to);
    /** Its result takes the place of the query's last one. */
    const give = (run: Partial<Outcome>) => {
      const r = keep(kept, running?.at ?? null, { text: what.text, part, rows: null, did: null, failure: null, source: null, readAt: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }), ...run }, aside ? looked : null);
      kept = attach(r.list, doc, editor?.statements() ?? []);
      if (!aside) looked = r.id;
      return r.id;
    };
    aside = false;
    ready = mistake = null;
    written = '';
    editor.mark(null);
    let outside = false;
    try {
      const args = { sql: b.sql, typed: what.text, values, limit: LIMIT };
      const w: Written = writes ? await call<Written>('db_write', { id, change: { ...args, outside: how === 'outside' } }) : { rows: await call<Rows>('db_read', { id, ...args }), changed: null, waitsMs: null };
      if (gone) return;
      const mine = give({
        rows: w.rows,
        did: w.changed !== null ? changedText(w.changed) : null,
        source: w.changed === null && w.waitsMs === null && w.rows.columns.length ? { sql: b.sql, values } : null,
      });
      if (w.waitsMs !== null) {
        now = Date.now();
        pending = { changed: w.changed, until: now + w.waitsMs, id: mine };
      }
      // A table may have been made or changed: the editor asks for its names again.
      if (writes && w.changed === null && !w.rows.columns.length) book.clear();
    } catch (e) {
      const error = asDbError(e);
      // The rows of an earlier statement stay when the connection goes; an error replaces them.
      if (error.kind === 'ended') lost(error.message);
      else if (error.kind === 'unknown') lost(error.message, true);
      else if (writes && conn !== id) give({ did: 'It is not known whether this change was saved.', unsure: true });
      else {
        outside = how === 'write' && error.kind === 'statement' && error.outside;
        const at = placed(error, b, what);
        give({ failure: { error, ms: Date.now() - since, at: at && { from: at.from - what.from, to: at.to - what.from }, direct: how === 'direct' } });
      }
    } finally {
      running = null;
    }
    if (outside && (await confirmAction('Run it outside a transaction?', `“${oneLine(what.text).slice(0, 120)}” cannot run in one, so it has not run. By itself it cannot be rolled back, and stopping it may leave it half done.`, 'Run'))) {
      if (unlocked && editor.text().slice(what.from, what.to) === what.text) await send(what, 'outside');
    }
  }

  // ----- A result's rows, sorted and filtered by their columns (OCU-131) -----

  /** The result's own query again, reading only, whatever this tab may do. */
  async function readAs(k: Kept, shape: Shape, limit: number, over: boolean): Promise<Rows> {
    const [id, from] = [conn, k.run.source];
    if (phase !== 'open' || id === null || busy || !from) throw { kind: 'other', message: 'The database is busy.' } satisfies DbError;
    // With a place its Stop is over the rows, as when the query itself runs.
    running = { since: Date.now(), stopping: false, ...(over && { at: k.at }) };
    if (over) aside = false;
    try {
      return await call<Rows>('db_read', { id, ...from, typed: '', limit, shape });
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended') lost(error.message);
      throw error;
    } finally {
      running = null;
    }
  }
  /** A column's values are being counted. */
  let counting: Promise<unknown> | null = null;
  async function reshape(k: Kept, shaped: Shaped) {
    if (counting) {
      // Chosen without waiting for them.
      void stop();
      await counting;
    }
    if (phase !== 'open' || busy) return;
    const from = k.run.source;
    const put = (next: (x: Kept) => Partial<Kept>) => (kept = kept.map((x) => (x.id === k.id && x.run.source === from ? { ...x, ...next(x) } : x)));
    try {
      const rows = await readAs(k, toShape(k.run.rows?.columns ?? [], shaped), LIMIT, true);
      if (!gone) put((x) => ({ shaped, refused: '', shut: false, run: { ...x.run, rows, readAt: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) } }));
    } catch (e) {
      const error = asDbError(e);
      if (!gone) put(() => ({ refused: error.kind === 'stopped' || error.kind === 'ended' ? '' : `Not done: ${errorText(error)}` }));
    }
  }
  async function valuesOf(k: Kept, column: number): Promise<Listed> {
    const count = readAs(k, toCount(k.run.rows?.columns ?? [], k.shaped ?? AS_IT_CAME, column), MOST_VALUES, false);
    const over = count.then(
      () => {},
      () => {},
    );
    counting = over;
    void over.then(() => counting === over && (counting = null));
    const r = await count;
    return listed(r.rows, r.more);
  }

  // ----- Changing data (PROPOSAL.md §2) -----

  const secondsLeft = $derived(pending ? Math.max(0, Math.ceil((pending.until - now) / 1000)) : 0);

  async function unlock() {
    const id = conn;
    if (id === null || phase !== 'open') return;
    try {
      const waits = await invoke<number | null>('db_waits', { id });
      const text = waits
        ? `What Run changes waits for Commit, ${waits} seconds at most, and is rolled back after that.`
        : 'What Run changes is saved at once, and there is no Undo. To be asked for Commit each time, turn on “Warn in the title bar” in its folder’s settings.';
      if (!(await confirmAction(`Let this tab change data in ${about?.database ?? host}?`, `${text} The tab only reads again once it is locked, closed or connected anew.`, 'Unlock')) || conn !== id) return;
      await invoke('db_unlock', { id });
      if (conn === id && phase === 'open') unlocked = true;
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended') lost(error.message);
      else note = `Not unlocked: ${errorText(error)}`;
    }
    if (mode === 'query') editor?.focus();
  }
  async function lock() {
    const id = conn;
    if (id === null) return;
    const waited = !!pending;
    unlocked = false;
    try {
      await invoke('db_lock', { id });
      if (waited) rolledBack('The tab is locked, and the change that waited is rolled back.');
    } catch (e) {
      note = errorText(asDbError(e));
    }
  }

  /** Nothing of the change is left: the rows it gave are not in the database. */
  function rolledBack(words: string) {
    if (pending) amend(pending.id, { rows: null, source: null, did: words });
    pending = null;
  }

  async function commit() {
    const id = conn;
    if (id === null || !pending || settling) return;
    settling = true;
    const { changed, id: of } = pending;
    try {
      await call('db_commit', { id });
      pending = null;
      amend(of, { did: changed === null ? 'Committed' : `${changedText(changed)}, committed` });
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended') lost(error.message);
      else if (error.kind === 'unknown') lost(error.message, true);
      else if (error.kind === 'waits') note = errorText(error);
      else if (conn !== id) amend(of, { rows: null, source: null, unsure: true, did: 'It is not known whether this change was saved.' });
      else {
        rolledBack('Rolled back');
        amend(of, { did: null, failure: { error, ms: 0, at: null, commit: true } });
      }
    } finally {
      settling = false;
    }
  }
  /** `late`: nobody chose in time. The core rolls it back too, by its own clock. */
  async function rollBack(late = false) {
    const id = conn;
    if (id === null || !pending || settling) return;
    settling = true;
    try {
      await call('db_roll_back', { id });
      rolledBack(late ? 'Nobody chose Commit in time: the change is rolled back.' : 'The change is rolled back.');
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended') lost(error.message);
      else rolledBack(`The change is not committed (${errorText(error)}).`);
    } finally {
      settling = false;
    }
  }
  $effect(() => {
    if (!pending) return;
    const until = pending.until;
    const timer = setInterval(() => {
      now = Date.now();
      if (now >= until) void rollBack(true);
    }, 250);
    return () => clearInterval(timer);
  });

  // ----- Export -----

  let menuAt = $state.raw<{ x: number; y: number } | null>(null);
  const source = $derived(outcome?.source ?? null);
  const exportable = $derived(mode === 'query' ? source : mode === 'rows' ? object : mode === 'relations' ? relationsDrawn : null);
  async function exportDiagram(format: 'md' | 'png' | 'svg') {
    note = written = '';
    try {
      const path = await relationsView?.save(format);
      if (path) written = `The diagram was written to ${path}.`;
    } catch (e) {
      note = said = `Not exported: ${errorMessage(e)}`;
    }
  }
  async function exportAs(format: 'csv' | 'json') {
    const id = conn;
    if (id === null || phase !== 'open' || running || paging || pending || exporting) return;
    const table = mode === 'rows' && object;
    const what = table ? { table: tableView?.shownRows() } : source && { query: { ...source, shape: toShape(outcome?.rows?.columns ?? [], shownResult?.shaped ?? AS_IT_CAME) } };
    if (!what) return;
    exporting = true;
    note = written = '';
    // It runs once its file is chosen: from then on it has a count.
    const timer = setInterval(async () => {
      const n = await invoke<number | null>('db_progress', { id }).catch(() => null);
      if (n === null || !exporting) return;
      running = { since: running?.since ?? Date.now(), stopping: running?.stopping ?? false, exported: n };
    }, 250);
    try {
      const done = await call<{ rows: number; file: string; elapsedMs: number } | null>('db_export', { id, what, format, name: table ? table.name : (own?.query.name ?? `${about?.database ?? host} result`) });
      if (done) written = `${rowsText(done.rows, false)} written to ${done.file} in ${took(done.elapsedMs)}.`;
    } catch (e) {
      const error = asDbError(e);
      if (error.kind === 'ended') lost(error.message);
      note = said = error.kind === 'stopped' ? 'The export was stopped: no file was written.' : `Not exported: ${errorText(error)}`;
    } finally {
      clearInterval(timer);
      exporting = false;
      running = null;
    }
  }

  /** Marks an error's place in the editor, unless the text has changed since. */
  function placed(error: DbError, b: Bound, what: Span & { text: string }): Span | null {
    if (error.kind !== 'statement' || !error.place || editor?.text().slice(what.from, what.to) !== what.text) return null;
    const w = wordFrom(what.text, b.back(offsetOf(b.sql, ...error.place)));
    const at = { from: what.from + w.from, to: what.from + w.to };
    editor.mark(at);
    return at;
  }

  /** Something Skein itself sees wrong: nothing is sent. */
  function wrong(p: Span & { text: string }, from: number) {
    const at = { from: from + p.from, to: from + p.to };
    mistake = { error: { kind: 'other', message: p.text }, at, text: doc };
    ready = null;
    editor?.mark(at);
  }

  async function stop() {
    if (paging) return void tableView?.stop();
    if (!running || running.stopping || conn === null) return;
    running.stopping = true;
    try {
      await invoke('db_stop', { id: conn });
    } catch (e) {
      note = `Not stopped: ${errorText(asDbError(e))}`;
    }
    // It may have been too late or too early: Stop can be pressed again.
    setTimeout(() => running && (running.stopping = false), 2000);
  }

  /** An error's place as the editor counts it: its line in the whole text. None once its query has changed. */
  const wrongAt = $derived.by((): Span | null => {
    if (mistake) return mistake.at;
    const at = outcome?.failure?.at;
    const start = shownResult?.at?.from;
    return at && start !== undefined && !shownResult?.older ? { from: start + at.from, to: start + at.to } : null;
  });
  const place = $derived.by(() => {
    if (!wrongAt) return null;
    const before = doc.slice(0, wrongAt.from);
    return { line: before.split('\n').length, column: [...before.slice(before.lastIndexOf('\n') + 1)].length + 1 };
  });
  function goToPlace() {
    if (!wrongAt) return;
    editor?.mark(wrongAt, true);
    editor?.focus();
  }

  // ----- Beside the queries -----
  const results = $derived(inOrder(kept));
  /** A single query needs no name for its result. */
  const named = $derived(kept.length > 1 || (kept.length === 1 && (count > 1 || !kept[0].at || !shownResult)));
  $effect(() => {
    editor?.show({
      // A quick statement does not dim them.
      can: phase === 'open' && (!busy || (!!running && !slow)),
      writes: unlocked,
      running: slow && running?.at ? { at: running.at.from, stopping: running.stopping } : null,
      shown: shownResult?.at ?? null,
      said: kept.flatMap((k) => (k.at && !k.older ? [{ at: k.at.from, text: saidText(k.run) }] : [])),
      kept: !!own && !edited,
    });
  });

  // ----- What the title bar, the status bar and the tab say -----
  const words = $derived(
    pending
      ? 'open transaction'
      : mode !== 'query' && !slow
      ? mode === 'relations' ? relationsWords : tableWords
      : slow
      ? running?.exported !== undefined
        ? `exporting, ${rowsText(running.exported, false)}`
        : `running, ${runningFor}`
      : ready || mistake
        ? 'nothing has run'
        : outcome
          ? [
              outcome.failure ? `${gaveText(outcome)} · ${took(outcome.failure.ms)}` : gaveText(outcome),
              !outcome.failure && outcome.rows && (phase === 'lost' ? `read at ${outcome.readAt}` : took(outcome.rows.elapsedMs)),
              shownResult?.older && 'from the older text',
            ]
              .filter(Boolean)
              .join(' · ')
          : null,
  );
  $effect(() => {
    tab.db = { state: phase, result: words, about, waiting: !!pending, unlocked };
  });

  // ----- The text, its values and its saved query -----

  /** The editor's text and what of it Run takes, for what is shown around it. */
  let doc = $state('');
  let labels = $state.raw<string[]>([]);
  let fallbacks = $state.raw<Record<string, string>>({});
  /** The bound text of the statement the fields are for, to tell whether the check was of it. */
  let boundSql = $state('');
  let link = $state.raw<Link | null>(null);
  /** The tab's own text is in the editor: from here on the tab keeps what is typed. */
  let restored = false;
  function changed() {
    if (!editor) return;
    doc = editor.text();
    link = editor.link();
    const all = editor.statements();
    count = all.length;
    kept = attach(kept, doc, all);
    if (restored) layout.setSessionText(tab.id, doc, link);
    const b = bind(editor.chosen()?.text ?? '', about?.dialect ?? null);
    boundSql = b.sql;
    fallbacks = b.fallbacks;
    if (b.labels.join('\0') !== labels.join('\0')) labels = b.labels;
    for (const l of b.labels) given[l] ??= { text: '', none: false };
    // Another text: what the check said is not of it.
    if (ready && ready.text !== doc) ready = null;
    if (mistake && mistake.text !== doc) mistake = null;
  }
  /** The text was edited: what is held by its place moves with it. */
  function follow(moves: Moves) {
    if (running?.at) running.at = moved(running.at, moves);
    kept = kept.map((k) => (k.at ? { ...k, at: moved(k.at, moves) } : k));
  }
  /** The values, by label: kept while the tab is open, never saved. */
  let given = $state<Record<string, Given>>({});
  /** What the database said of the text it checked. */
  let checked = $state.raw<{ sql: string; answer: Checked } | null>(null);
  const types = $derived(checked && checked.sql === boundSql ? checked.answer.values : []);

  /** The saved query in the editor, as its file is now; null when there is none, or it was deleted. */
  const own = $derived(link ? (queries.files.filter(isSaved).find((f) => f.file === link?.file) ?? null) : null);
  const edited = $derived(!!own && own.query.sql.trimEnd() !== doc.trimEnd());
  /** Why what is typed here is gone after a restart. A saved query's text is in its file. */
  const notKept = $derived(own && !edited ? null : whyNotKept({ sql: doc, was: link?.was }));
  const barQueries = $derived(queries.files.filter(isSaved).filter((f) => f.query.bar && applies(f, database)));

  function offer(word: string) {
    const q = withWord(queries.files, word, database);
    return q && { name: q.query.name, file: q.file, sql: q.query.sql };
  }

  let checking: Promise<void> = Promise.resolve();

  /** The query last put below other text: where it is, while the text is as it was then. */
  let put: { text: string; name?: string; at: Span } | null = null;
  function ownPart(): Span[] {
    const all = statements(doc, about?.dialect ?? null);
    const at = put?.text === doc ? put.at : null;
    return at ? all.filter((s) => s.to > at.from && s.from < at.to) : all;
  }

  /** Has the database read the text without running it: errors, the values' types, the columns. */
  function check(): Promise<void> {
    const text = doc;
    const name = put?.text === text ? put.name : undefined;
    const all = ownPart();
    if (!editor || !all.length) return checking;
    if (all.length > 1) {
      ready = { text, name, state: 'several' };
      return checking;
    }
    const what = { ...all[0], text: text.slice(all[0].from, all[0].to) };
    const b = bind(what.text, about?.dialect ?? null);
    if (b.problem) {
      wrong(b.problem, what.from);
      return checking;
    }
    const id = conn;
    if (phase !== 'open' || id === null) {
      ready = { text, name, state: 'offline' };
      return checking;
    }
    const mine = (ready = { text, name, state: 'checking' });
    checking = call<Checked>('db_check', { id, sql: b.sql }).then(
      (answer) => {
        if (gone || ready !== mine) return;
        checked = { sql: b.sql, answer };
        ready = { text, name, state: 'checked' };
      },
      (e) => {
        if (gone || ready !== mine) return;
        const error = asDbError(e);
        if (error.kind === 'ended') {
          ready = { text, name, state: 'offline' };
          return lost(error.message);
        }
        ready = null;
        mistake = { error, at: placed(error, b, what), text };
      },
    );
    return checking;
  }

  /** Puts a query in the editor as one edit, so Undo takes it out: as its text when there is none, else
   *  below what is there. `reuse`: not again when it is there. False when it has no place, and says so. */
  function putIn(q: Piece, whose: Link | null, reuse: boolean): boolean {
    if (!editor) return false;
    showQuery();
    const text = editor.text();
    const dialect = about?.dialect ?? null;
    if (!text.trim()) {
      put = null;
      editor.load(q.sql, whose);
      return true;
    }
    const there = reuse || text.trim() === q.sql.trim() ? placeOf(text, q, dialect) : null;
    if (there) {
      put = { text, name: q.name, at: there };
      editor.go(there.from);
      return true;
    }
    const p = putBelow(text, q, dialect);
    if (!p) {
      note = said = 'A quote or a comment in the editor is never closed, and a query put below it would be part of it. Close it first.';
      return false;
    }
    put = { text: p.text, name: q.name, at: { from: p.at, to: p.text.length } };
    editor.add(p);
    return true;
  }
  function load(q: Saved, reuse = false): boolean {
    const { name, description, sql } = q.query;
    if (!putIn({ name, description, sql }, { file: q.file, was: sql }, reuse)) return false;
    fresh();
    return true;
  }
  /** A saved query is in the editor: what was shown was another's, and stays under its own name. */
  function fresh() {
    if (note === said) note = '';
    editor?.mark(null);
    // A change that waits stays in sight, and is not hidden under another query's check.
    if (!pending) looked = null;
    mistake = null;
    changed();
    if (!pending) void check();
  }

  /** What was said about a chosen query: gone with the next one. */
  let said = '';

  let loaded: (e: SqlEditor) => void = () => {};
  const editorLoaded = new Promise<SqlEditor>((done) => (loaded = done));

  /** A saved query chosen for this tab, from anywhere: loaded, or run directly (`queries.ts`). */
  export async function take(q: Saved, way: Way) {
    await editorLoaded;
    if (gone) return;
    if (pending) return void (note = said = 'A change waits: Commit it or Roll Back first.');
    await useQuery(q, action(q.query, way), {
      dialect: () => about?.dialect ?? null,
      busy: () => busy,
      load,
      text: () => editor?.text() ?? '',
      say: (what) => (note = said = what),
      async ask(labels, fallbacks) {
        const answer = await askvalues(q.query.name, about?.database ?? host, labels, fallbacks, given);
        if (!answer || gone) return false;
        given = { ...given, ...answer };
        return true;
      },
      async connected() {
        // A tab just opened for it connects now; one that lost its connection does not again.
        begin();
        await opened;
        await checking;
        return !gone && phase === 'open';
      },
      async read() {
        const at = editor && ownPart()[0];
        if (at && editor) await send({ ...at, text: editor.text().slice(at.from, at.to) }, 'direct');
      },
    });
    if (active) focus();
  }

  /** A query's file was renamed with its query. */
  export function renamed(from: string, to: string) {
    const l = editor?.link();
    if (editor && l?.file === from) editor.relink({ ...l, file: to });
  }

  /** ⌘S: to the query's file, or as a new query. */
  async function save() {
    if (!editor || !doc.trim()) return;
    const text = editor.text();
    try {
      const l = editor.link();
      if (!own || !l) {
        const file = await onsaveas(text, database);
        if (file !== null && !gone) editor.relink({ file, was: text });
        return editor.focus();
      }
      if (!edited) return;
      const q = own;
      if (!(await invoke<boolean>('query_save_text', { file: q.file, sql: text, was: l.was }))) {
        const title = `“${q.query.name}” was changed elsewhere. Replace it?`;
        if (!(await confirmAction(title, 'Its file no longer holds the text you loaded. Replacing it loses that change.', 'Replace'))) return editor.focus();
        if (!(await invoke<boolean>('query_save_text', { file: q.file, sql: text, was: q.query.sql }))) throw 'it was changed again';
      }
      if (!gone) editor.relink({ file: q.file, was: text });
      editor.focus();
    } catch (e) {
      note = `Not saved: ${e}`;
    }
  }

  /** One of several queries, saved by itself: the text stays what it was. */
  async function saveOne(sql: string) {
    try {
      await onsaveas(sql, database);
      editor?.focus();
    } catch (e) {
      note = `Not saved: ${e}`;
    }
  }

  // ----- The editor -----

  $effect(() => editor?.size({ font: textSize.font, line: textSize.line }));

  onMount(() => {
    void import('./sqlEditor')
      .then(({ sqlEditor }) => {
        if (gone) return;
        editor = sqlEditor(editorBox, { size: textSize, hint: `select … (${mod}⏎ runs the statement under the caret)`, mod, onrun: () => void run(), onstop: () => void stop(), onsave: (one) => void (one === null ? save() : saveOne(one)), onedit: follow, onchange: changed, offer, onloaded: fresh, names: (at) => namesFor(at, book) });
        if (about) editor.dialect(about.dialect);
        const kept = layout.tabById(tab.id)?.session;
        if (kept?.sql) editor.load(kept.sql, kept.query && kept.was !== undefined ? { file: kept.query, was: kept.was } : null);
        restored = true;
        loaded(editor);
        if (active) focus();
      })
      .catch((e) => (note = `The editor did not load: ${e}`));
  });

  /** The keys, from the app (this tab was picked). */
  export function focus() {
    // Never from a dialog: what is typed for it (a password) must not land in the editor.
    if (historyOpen || document.querySelector('.tk-backdrop:not([inert])')) return;
    if (mode === 'query') editor?.focus();
    else tableView?.focus();
  }

  const syntax = $derived.by(() => {
    const s = resolveTerminal({ follow: 'interface' }, appearance(), customSchemes.byId).syntax;
    return Object.entries(s)
      .map(([k, v]) => `--hl-${k}:${v}`)
      .join(';');
  });

  const HEIGHT = 'skein.sqlHeight';
  const MIN_EDITOR = 48;
  const MIN_RESULT = 96;
  let editorHeight = $state(readHeight());
  function readHeight(): number {
    try {
      return Number(localStorage.getItem(HEIGHT)) || 150;
    } catch {
      return 150;
    }
  }
  function size(h: number, keep = false) {
    const room = (root?.clientHeight ?? 600) - 26 - MIN_RESULT;
    editorHeight = Math.round(Math.max(MIN_EDITOR, Math.min(h, room)));
    if (!keep) return;
    try {
      localStorage.setItem(HEIGHT, String(editorHeight));
    } catch {
      /* a convenience only */
    }
  }
  function drag(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const grip = e.currentTarget as HTMLElement;
    const [y, h] = [e.clientY, editorBox.offsetHeight];
    grip.setPointerCapture(e.pointerId);
    const go = (m: PointerEvent) => size(h + m.clientY - y);
    grip.addEventListener('pointermove', go);
    grip.addEventListener(
      'lostpointercapture',
      () => {
        grip.removeEventListener('pointermove', go);
        size(editorHeight, true);
      },
      { once: true },
    );
  }

  // ----- The history -----

  let historyOpen = $state(false);
  const keeps = $derived((hosts.find(host)?.params as PgParams | SqliteParams | null | undefined)?.history !== false);
  function closeHistory(refocus: boolean) {
    historyOpen = false;
    if (refocus) void tick().then(() => editor?.focus());
  }
  async function clearHistory() {
    historyOpen = false;
    if (!(await confirmAction(`Clear the query history of ${host}?`, 'The statements kept for this database are forgotten on this computer. Nothing changes in the database.', 'Clear'))) return;
    await invoke('db_history_clear', { ...of }).catch((e) => (note = String(e)));
  }

  function keys(e: KeyboardEvent) {
    const held = mod === '⌘' ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!held || e.altKey || e.shiftKey) return;
    // From the rows too; the editor's own ⌘Enter has run already.
    if (e.key === 'Enter' && !e.defaultPrevented && mode === 'query') void run();
    else if (e.key === '.' && (running || paging)) void stop();
    else if (e.key.toLowerCase() === 's' && mode === 'query') void save();
    else return;
    e.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="database-tab"
  class:shown
  class:focused={framed && active}
  style={syntax}
  style:left={rect ? `${rect.x * 100}%` : null}
  style:top={rect ? `calc(${rect.y * 100}% + ${inset}px)` : null}
  style:width={rect ? `${rect.w * 100}%` : null}
  style:height={rect ? `calc(${rect.h * 100}% - ${inset + foot}px)` : null}
  onpointerdown={onfocused}
  onkeydown={keys}
  bind:this={root}
>
  <div class="bar" role="toolbar" aria-label="Query">
    <button class="tk-icon-btn tk-small" class:tk-on={holdsShown} aria-pressed={holdsShown} aria-label="Tables and views" title="Tables and views" onclick={toggleHolds}><Icon name="sidebar" size={12} /></button>
    <span class="name" title={tab.file ?? (about ? `${about.database} on ${host}` : host)}><Icon name="database" size={12} /><span>{about?.database ?? host}</span></span>
    <button class="tk-icon-btn tk-small" class:cut={phase === 'lost' || (phase === 'closed' && !!trouble)} aria-label={again} aria-busy={phase === 'opening'} disabled={!mayReconnect} title={phase === 'opening' ? `Connecting to ${host}…` : phase === 'lost' ? `${again}: the connection was lost at ${lostAt}` : `${again}: a new connection to ${host}, also when this one does not answer`} onclick={() => void reconnect()}
      >{#if phase === 'opening'}<span class="spin" aria-hidden="true"></span>{:else}<Icon name="reconnect" size={12} />{/if}</button
    >
    <!-- Always there, so nothing moves: the rows and the structure wait for a table; the relations are a schema's too. -->
    <span class="views" role="group" aria-label="What is shown">
      <!-- Icons, and the name of the one that is shown (OCU-106). -->
      {#each [['query', 'Query'], ['rows', 'Rows'], ['structure', 'Structure'], ['relations', 'Relations']] as const as [m, label] (m)}
        <button class="tk-btn" class:tk-on={mode === m} aria-pressed={mode === m} aria-label={label} disabled={(m === 'rows' || m === 'structure') && !object} title={m === 'query' ? 'Query: the editor' : m === 'relations' ? 'Relations: how the tables point to each other' : object ? `${label} of ${object.schema}.${object.name}` : `${label}: choose a table in the list first`} onclick={() => (m === 'query' ? (showQuery(), focus()) : showTable(m))}><Icon name={m} size={12} /><span class="label" class:open={mode === m}><span>{label}</span></span></button>
      {/each}
    </span>
    {#if mode !== 'query'}
      {#if object}<span class="own" title="{object.schema}.{object.name}"><span>{object.schema}.{object.name}</span></span>{/if}
    {:else}
      {#if own}
        <span class="own" title={edited ? `“${own.query.name}”, changed: ${mod}S saves it` : `The saved query “${own.query.name}”`}>
          <span>{own.query.name}</span>{#if edited}<i class="dot" role="img" aria-label="changed, not saved"></i>{/if}
        </span>
      {/if}
      <button class="tk-icon-btn tk-small" disabled={!doc.trim() || (!!own && !edited)} aria-label="Save the query" title="{own ? 'Save' : 'Save as a query'} ({mod}S)" onclick={() => void save()}><Icon name="save" size={12} /></button>
      {#if notKept}
        <span class="own unkept" role="status" title={notKept === 'secret' ? 'This text is here while the tab is open, and gone after a restart: Kairo writes no password, token or key to its files. Write {{ask:Name}} in the secret’s place and it is asked for instead.' : 'This text is here while the tab is open, and gone after a restart: it is too long. Copy it into a file to keep it.'}
          ><Icon name="alert" size={12} /><span>Not kept: {notKept === 'secret' ? 'may hold a secret' : 'too long'}</span></span
        >
      {/if}
    {/if}
    <span class="space"></span>
    {#if about?.protection.warn}
      <span class="alarm" role="img" aria-label={about.protection.text} title="{about.protection.text}: {about.protection.detail}"><Icon name="alert" size={12} /></span>
    {/if}
    <span class="tools">
      <button class="tk-icon-btn tk-small" class:tk-on={recordShown && canRecord} aria-pressed={recordShown && canRecord} aria-label="Record" disabled={!canRecord} title={canRecord ? 'Record: the selected row by itself, a column under the other' : 'Record: there is no row to show'} onclick={toggleRecord}><Icon name="record" size={12} /></button>
      {#if unlocked}
        <button class="tk-icon-btn tk-small writes" aria-label="Lock" disabled={!!running || settling} title="This tab can change data. Click to lock it{pending ? ' and roll back the change that waits' : ''}" onclick={() => void lock()}><Icon name="unlocked" size={12} /></button>
      {:else}
        <button class="tk-icon-btn tk-small" aria-label="Unlock…" disabled={phase !== 'open' || busy} title="Read-only: the database itself refuses to change data. Click to let this tab change data" onclick={() => void unlock()}><Icon name="lock" size={12} /></button>
      {/if}
      <button class="tk-icon-btn tk-small history-btn" class:tk-on={historyOpen} aria-expanded={historyOpen} aria-label="History" title="History: what was run" onclick={() => (historyOpen ? closeHistory(true) : (historyOpen = true))}><Icon name="history" size={12} /></button>
      <button
        class="tk-icon-btn tk-small"
        class:tk-on={!!menuAt}
        aria-haspopup="menu"
        aria-label="Export…"
        disabled={phase !== 'open' || busy || !exportable}
        title={mode === 'query' ? 'Export: run the query of these rows again, reading only, and write all its rows to a CSV or JSON file' : mode === 'relations' ? 'Export the diagram: a note, PNG or SVG' : 'Export: write all the rows of this table that pass the filter to a CSV or JSON file'}
        onclick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          menuAt = { x: r.left, y: r.bottom + 2 };
        }}><Icon name="export" size={12} /></button>
    </span>
  </div>

  {#if phase === 'lost'}
    <div class="tk-banner tk-error" role="alert" transition:heightMotion>
      <Icon name="unplug" size={13} />
      <span class="tk-banner-text"
        ><b>{tab.file ? `${host} was closed` : `The connection to ${host} was lost`} at {lostAt}</b> ({trouble}).{lostChange ? ` ${lostChange}` : ''}{outcome?.rows ? ' The rows below are from before.' : ''}</span
      >
      <button class="tk-btn" onclick={open}>{again}</button>
    </div>
  {/if}
  <!-- Said in the result's place when nothing else is there. -->
  {#if phase === 'closed' && trouble && (mode !== 'query' || outcome || mistake || ready)}
    <div class="tk-banner tk-error" role="alert" transition:heightMotion>
      <Icon name="unplug" size={13} />
      <span class="tk-banner-text"><b>{tab.file ? `${host} did not open.` : `Not connected to ${host}.`}</b> {trouble}</span>
      <button class="tk-btn" onclick={open}>Try Again</button>
    </div>
  {/if}
  {#if pending}
    <div class="tk-banner tk-warn" role="alert" transition:heightMotion>
      <Icon name="alert" size={13} />
      <span class="tk-banner-text"><b>{waitingText(pending.changed)}</b> Rolls back in <span class="count">{secondsLeft}</span> s.</span>
      <button class="tk-btn" disabled={settling} onclick={() => void rollBack()}>Roll Back</button>
      <button class="tk-btn tk-primary" disabled={settling} onclick={() => void commit()}>Commit</button>
    </div>
  {/if}
  {#if slow && running?.exported !== undefined}
    <div class="tk-banner" role="status" transition:heightMotion>
      <Icon name="export" size={13} />
      <span class="tk-banner-text">Exporting: {rowsText(running.exported, false)} so far</span>
      <button class="tk-btn tk-danger" onclick={stop} disabled={running.stopping} title="Stop it ({mod}.)">{running.stopping ? 'Stopping…' : 'Stop'}</button>
    </div>
  {/if}
  {#if written}
    <div class="tk-banner" role="status" transition:heightMotion>
      <Icon name="export" size={13} />
      <span class="tk-banner-text">{written}</span>
      <button class="tk-icon-btn tk-small" aria-label="Dismiss" onclick={() => (written = '')}><Icon name="close" size={12} /></button>
    </div>
  {/if}
  {#if note}
    <div class="tk-banner tk-warn" role="status" transition:heightMotion>
      <Icon name="alert" size={13} />
      <span class="tk-banner-text">{note}</span>
      <button class="tk-icon-btn tk-small" aria-label="Dismiss" onclick={() => (note = '')}><Icon name="close" size={12} /></button>
    </div>
  {/if}

  <div class="work">
  {#if holdsShown}
    <div class="holds" style:width="{holdsWidth}px">
      <ObjectList {ask} {session} {busy} current={mode === 'query' ? null : object} bind:open={openSchemas} onopen={openObject} onrefresh={() => (book.clear(), tableView?.refresh(), relationsView?.refresh())} />
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="edge"
        role="separator"
        aria-orientation="vertical"
        aria-label="The list's width"
        aria-valuenow={holdsWidth}
        tabindex="0"
        onpointerdown={dragWidth}
        ondblclick={() => widen(200, true)}
        onkeydown={(e) => {
          if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
          e.preventDefault();
          widen(holdsWidth + (e.key === 'ArrowLeft' ? -20 : 20), true);
        }}
      ></div>
    </div>
  {/if}
  <div class="main">
  {#if object}
    {@const off = mode === 'query' || mode === 'relations'}
    <div class="over" class:under={off} inert={off}>
      <TableView bind:this={tableView} {object} view={tableSide} shown={mode !== 'relations'} {ask} busy={!!running || !!pending || exporting} connected={phase === 'open'} {copy} onwords={(w) => (tableWords = w)} onreading={(r) => (paging = r)} bind:hasRows={tableHasRows} record={recordShown && mode === 'rows'} onrecord={toggleRecord} onfollow={followKey} dialect={about?.dialect ?? null} />
    </div>
  {/if}
  {#if related}
    <div class="over" class:under={mode !== 'relations'} inert={mode !== 'relations'}>
      <RelationsView bind:this={relationsView} bind:drawn={relationsDrawn} {object} schema={schemaShown} shown={mode === 'relations'} {ask} busy={!!running || !!pending || exporting || paging} connected={phase === 'open'} {looks} onpick={(o) => (object = o)} onwords={(w) => (relationsWords = w)} />
    </div>
  {/if}
  <!-- Under a table it stays as it is: its text, its rows, where they were scrolled to. -->
  <div class="query" class:under={mode !== 'query'} inert={mode !== 'query'}>
  <div class="editor" style:height="{editorHeight}px" bind:this={editorBox}></div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="split"
    role="separator"
    aria-orientation="horizontal"
    aria-label="The editor's height"
    aria-valuenow={editorHeight}
    tabindex="0"
    onpointerdown={drag}
    onkeydown={(e) => {
      if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
      e.preventDefault();
      size(editorHeight + (e.key === 'ArrowUp' ? -20 : 20), true);
    }}
  ></div>

  {#if labels.length}
    <div class="values" role="group" aria-label="Values">
      {#each labels as l, i (l)}
        <label class="value">
          <span>{l}{#if types[i]}<small>{types[i]}</small>{/if}</span>
          <input
            value={given[l]?.none ? '' : given[l]?.text}
            placeholder={given[l]?.none ? 'NULL' : fallbacks[l]}
            oninput={(e) => (given[l] = { text: e.currentTarget.value, none: false })}
            onkeydown={(e) => {
              if (e.key !== 'Enter' || e.isComposing || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
              e.preventDefault();
              void run();
            }}
          />
          <button type="button" class="tk-btn null" class:tk-on={given[l]?.none} aria-pressed={!!given[l]?.none} title="No value (NULL)" onclick={() => (given[l] = { text: given[l]?.text ?? '', none: !given[l]?.none })}>NULL</button>
        </label>
      {/each}
    </div>
  {/if}

  {#if named}
    <div class="results" role="toolbar" aria-label="Results">
      {#each results as k (k.id)}
        {@const text = placeText(k, doc)}
        <div class="one" class:at={shownResult?.id === k.id}>
          <button type="button" class="pick" aria-pressed={shownResult?.id === k.id} title="{oneLine(k.run.text)}{k.older ? '\nThe query was edited after this result.' : k.at ? '' : '\nThis query is not in the editor any more.'}" onclick={() => look(k.id)}
            ><span class:gone={!k.at}>{text}</span><small>{gaveText(k.run)}{k.older ? ', older text' : ''}</small></button
          >
          <button type="button" class="tk-tab-close" aria-label="Close the result of {text}" title={pending?.id === k.id ? 'Its change waits: Commit or Roll Back first' : 'Close this result'} disabled={pending?.id === k.id} onclick={() => closeResult(k.id)}><Icon name="close" size={11} /></button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="result">
    <!-- Each stays as it was left: its columns' widths, where it was scrolled to, what was selected. -->
    {#each kept as k (k.id)}
      {@const rows = k.run.rows}
      {@const on = shownResult?.id === k.id && !waits}
      {#if rows?.columns.length}
        {@const left = leftOut(rows)}
        <div class="rows" class:under={!on} inert={!on}>
          {#if left && !k.shut}
            <div class="tk-banner" role="status">
              <span class="tk-banner-text">{left}</span>
              <button class="tk-icon-btn tk-small" aria-label="Dismiss" onclick={() => (kept = kept.map((x) => (x.id === k.id ? { ...x, shut: true } : x)))}><Icon name="close" size={12} /></button>
            </div>
          {/if}
          <RecordRows columns={rows?.columns ?? []} rows={rows?.rows ?? []} record={recordShown && on} oncopy={copy} onclose={toggleRecord} shaped={k.shaped} trouble={k.refused} dialect={about?.dialect ?? null} values={(c) => valuesOf(k, c)} quick={!rows.more && rows.elapsedMs < 1000} onstop={() => void stop()} onshape={k.run.source && canShape(k.run.source.sql, about?.dialect ?? null) ? (next) => void reshape(k, next) : undefined} />
          {#if !rows.rows.length}<p class="none">{k.shaped?.filters.length ? 'No row passes the filter.' : 'No rows.'}</p>{/if}
        </div>
      {/if}
    {/each}
    {#if waits}
      <div class="wait" role="status">
        <span class="spin" aria-hidden="true"></span>
        <span>Running for {runningFor}</span>
        <button class="tk-btn tk-danger" onclick={stop} disabled={running?.stopping} title="Stop it ({mod}.)">{running?.stopping ? 'Stopping…' : 'Stop'}</button>
      </div>
    {:else if mistake || outcome?.failure}
      {@const failure = mistake ? null : outcome?.failure}
      {@const e = (mistake ?? failure)!.error}
      <div class="failure" role="alert">
        {#if e.kind === 'stopped'}
          <p>Stopped after {took(failure?.ms ?? 0)}.</p>
        {:else}
          {#if mistake}<p>This query has a mistake. Nothing has run.</p>{/if}
          {#if failure?.commit}<p>The database refused to commit the change. It is rolled back: nothing was changed.</p>{/if}
          <p class="wrong tk-sel">{errorText(e)}</p>
          {#if failure?.direct && e.kind === 'statement' && e.writes}
            <p>A saved query run directly only reads, and this one changes data. Nothing was changed. It is in the editor.</p>
          {/if}
          {#if !failure?.direct && e.kind === 'statement' && e.writes && !unlocked}
            <p>This query changes data, and this tab only reads. Nothing was changed. To let the tab change data, click the padlock.</p>
          {/if}
          {#if e.kind !== 'statement' && place}<p class="where"><button class="link" onclick={goToPlace}>Line {place.line}, column {place.column}</button></p>{/if}
          {#if e.kind === 'statement'}
            {#if e.detail}<p class="tk-sel">{e.detail}</p>{/if}
            {#if e.hint}<p class="tk-sel">Hint: {e.hint}</p>{/if}
            <p class="where">
              {#if place}<button class="link" onclick={goToPlace}>Line {place.line}, column {place.column}</button>{' · '}{/if}{e.system} {e.code}
            </p>
          {/if}
        {/if}
      </div>
    {:else if outcome?.rows}
      {#if !outcome.rows.columns.length}
        <div class="failure"><p>{outcome.did ? `${outcome.did}.` : 'Done. It returns no rows.'}</p></div>
      {/if}
    {:else if outcome}
      <div class="failure" role="status"><p>{outcome.did}</p></div>
    {:else if ready}
      <div class="tk-empty fill" role="status">
        <Icon name="queries" size={32} strokeWidth={1.5} />
        <p>
          {ready.name ?? own?.query.name ?? 'The query'} is loaded. Nothing has run.<br />
          {#if ready.state === 'several'}
            It holds several statements: {mod}⏎ runs the one under the caret.
          {:else if ready.state === 'offline'}
            Not checked: there is no connection.
          {:else}
            {mod}⏎ runs it.{ready.state === 'checking' ? ' Checking it…' : ''}
          {/if}
        </p>
        {#if ready.state === 'checked' && checked?.answer.columns.length}
          <p class="why">Columns: {checked.answer.columns.map((c) => c.name).join(', ')}</p>
        {/if}
      </div>
    {:else if phase === 'opening'}
      <div class="wait" role="status"><span class="spin" aria-hidden="true"></span><span>{tab.file ? 'Opening' : 'Connecting to'} {host}…</span></div>
    {:else if phase === 'closed' && trouble}
      <div class="tk-empty fill" role="alert">
        <Icon name="unplug" size={32} strokeWidth={1.5} />
        <p>{tab.file ? `${host} did not open.` : `Not connected to ${host}.`}<br /><span class="why tk-sel">{trouble}</span></p>
        <button class="tk-btn" onclick={open}>Try Again</button>
      </div>
    {:else}
      <div class="tk-empty fill">
        <Icon name="database" size={32} strokeWidth={1.5} />
        <p>Write a query, then press {mod}⏎.<br />{unlocked ? 'Statements here can change data.' : 'Statements here are read-only.'}</p>
      </div>
    {/if}
  </div>

  </div>
  </div>
  </div>

  {#if showBar}
    <div class="query-bar" role="toolbar" aria-label="Saved queries">
      <!-- What scrolls when they overflow; the Library stays at the right, as on a terminal's macro bar. -->
      <div class="bar-items">
      {#each barQueries as q (q.file)}
        <BarButton
          name={q.query.name}
          icon={q.query.icon}
          color={q.query.color}
          play={q.query.run}
          title={(q.query.run ? `Run “${q.query.name}”, reading only` : `Load “${q.query.name}”`) + (q.query.keys ? ` (${showKeys(q.query.keys, os)})` : '')}
          onclick={(e) => onquery(q, (mod === '⌘' ? e.metaKey : e.ctrlKey) ? 'new-tab' : 'bar')}
        />
      {:else}
        <span class="bar-says">No queries on the bar for this database: Settings › Library, “Show on the bar”.</span>
      {/each}
      </div>
      <button class="tk-icon-btn tk-small" class:tk-on={listOpen} aria-pressed={listOpen} aria-label="Library" title="Library: saved queries, macros and aliases" onclick={onlist}><Icon name="library" /></button>
    </div>
  {/if}

  {#if menuAt}
    {@const items = mode === 'relations'
      ? [
          { label: 'Note with the diagram…', run: () => void exportDiagram('md') },
          { label: 'PNG…', run: () => void exportDiagram('png') },
          { label: 'SVG…', run: () => void exportDiagram('svg') },
        ]
      : [
          { label: 'CSV…', run: () => void exportAs('csv') },
          { label: 'JSON…', run: () => void exportAs('json') },
        ]}
    <PaneMenu
      x={menuAt.x}
      y={menuAt.y}
      {items}
      onclose={(refocus) => {
        menuAt = null;
        if (refocus) focus();
      }}
    />
  {/if}
  {#if historyOpen}
    <QueryHistory
      {of}
      kept={keeps}
      onpick={(sql) => {
        if (pending) note = said = 'A change waits: Commit it or Roll Back first.';
        else if (running || paging) note = 'A statement is still running here: stop it, or wait for it.';
        else {
          if (note === said) note = '';
          putIn({ sql }, null, false);
        }
        closeHistory(true);
      }}
      onsave={(sql) => {
        closeHistory(false);
        void onsaveas(sql, database);
      }}
      onclear={() => void clearHistory()}
      onclose={closeHistory}
    />
  {/if}
</div>

<style>
  /* As a terminal's pane: laid out always, visible only when its tab is shown. */
  .database-tab {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    visibility: hidden;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    font-size: 12px;
  }
  .database-tab.shown {
    visibility: visible;
    z-index: 1;
  }
  /* A bar (STYLE.md, Bars): --bar-height, 22 px controls. */
  .bar {
    flex: none;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--bar-height);
    container-type: inline-size;
    padding: 0 4px 0 10px;
    border-bottom: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    white-space: nowrap;
    /* Narrower than all of its steps below, it scrolls: no button is out of reach. */
    overflow: auto hidden;
    scrollbar-width: none;
  }
  .bar > :not(.name, .own, .space) {
    flex: none;
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-weight: 500;
  }
  .name span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tools {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .alarm {
    display: inline-flex;
    color: var(--group-staging);
  }
  .writes,
  .writes:hover:not(:disabled) {
    color: var(--group-staging);
  }
  .cut,
  .cut:hover:not(:disabled) {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
  }
  /* Narrower: the tab has the name. */
  @container (max-width: 520px) {
    .name {
      display: none;
    }
  }
  /* The seconds do not move the words. */
  .count {
    display: inline-block;
    min-width: 2ch;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .space {
    flex: 1;
  }
  /* The first to give way when the bar is narrow. */
  .own {
    display: inline-flex;
    flex-shrink: 1000;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--text-secondary);
  }
  .own span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .unkept {
    gap: 5px;
    color: var(--group-staging);
    font-size: 11px;
  }
  /* As an unsaved file's dot in Kairo. */
  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-secondary);
  }
  .values {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    max-height: 40%;
    padding: 6px 10px;
    overflow-y: auto;
    border-bottom: 1px solid var(--border-divider);
    background: var(--bg-toolbar);
  }
  .value {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
  }
  .value small {
    margin-left: 5px;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .value input {
    box-sizing: border-box;
    flex: 0 1 160px;
    width: 160px;
    min-width: 60px;
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    background: var(--bg-app);
    color: var(--text-primary);
    font: inherit;
    font-family: var(--font-mono);
  }
  .value .null {
    padding: 0 6px;
    font-size: 11px;
  }
  .query-bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--bar-height);
    padding: 0 6px 0 10px;
    border-top: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    white-space: nowrap;
  }
  /* As the tab row: it scrolls, and no scrollbar takes a part of its height. */
  .bar-items {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 100%;
    overflow: auto hidden;
    scrollbar-width: none;
  }
  .bar-says {
    white-space: nowrap;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  /* One control of joined buttons. */
  .views {
    display: inline-flex;
    flex: none;
  }
  .views .tk-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    padding: 0 7px;
  }
  /* The name of the one that is shown: it opens and closes to its own width (theme-kit's Motion;
     at once under "Reduce motion"). Closed, it is not there for a reader or a search either. */
  .label {
    display: grid;
    grid-template-columns: 0fr;
    visibility: hidden;
    opacity: 0;
    transition-property: grid-template-columns, opacity, visibility;
    transition-duration: var(--motion-base);
    transition-timing-function: var(--ease-standard);
  }
  .label.open {
    grid-template-columns: 1fr;
    visibility: visible;
    opacity: 1;
  }
  .label > span {
    min-width: 0;
    overflow: hidden;
    /* The room beside the icon, which closes with the name. */
    text-indent: 5px;
    white-space: nowrap;
  }
  .views .tk-btn:not(:first-child) {
    margin-left: -1px;
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }
  .views .tk-btn:not(:last-child) {
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }
  .work {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .holds {
    position: relative;
    display: flex;
    flex: none;
    max-width: 60%;
    border-right: 1px solid var(--border-divider);
  }
  .edge {
    position: absolute;
    top: 0;
    right: -4px;
    bottom: 0;
    z-index: 5;
    width: 7px;
    cursor: col-resize;
    touch-action: none;
  }
  .edge:hover,
  .edge:focus-visible {
    background: linear-gradient(to right, transparent 3px, var(--accent-line) 3px 5px, transparent 5px);
    outline: none;
  }
  .main {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
  }
  .query {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .under {
    visibility: hidden;
  }
  .over {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
  }
  .editor {
    flex: none;
    min-height: 0;
    overflow: hidden;
    background: var(--bg-code);
  }
  /* A line to see, seven pixels to take. */
  .split {
    position: relative;
    z-index: 4;
    flex: none;
    height: 7px;
    margin: -3px 0;
    cursor: row-resize;
    touch-action: none;
  }
  .split::after {
    content: '';
    position: absolute;
    inset: 3px 0;
    background: var(--border-divider);
  }
  .split:hover::after,
  .split:focus-visible::after {
    background: var(--accent-line);
  }
  .split:focus-visible {
    outline: none;
  }
  /* The results by their queries' lines: a bar, as the tab row over it. */
  .results {
    display: flex;
    flex: none;
    box-sizing: border-box;
    height: var(--bar-height);
    overflow: auto hidden;
    scrollbar-width: none;
    border-bottom: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    white-space: nowrap;
  }
  .one {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    box-sizing: border-box;
    padding-right: 5px;
    border-right: 1px solid var(--border-divider);
    border-bottom: 2px solid transparent;
    color: var(--text-secondary);
  }
  .one:hover {
    background: var(--bg-item-hover);
    color: var(--text-primary);
  }
  .one.at {
    border-bottom-color: var(--accent-line);
    color: var(--text-primary);
  }
  .pick {
    display: inline-flex;
    align-items: center;
    align-self: stretch;
    gap: 6px;
    padding: 2px 4px 0 10px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }
  .pick small {
    color: var(--text-secondary);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .gone {
    font-style: italic;
  }
  .one .tk-tab-close {
    opacity: 0.7;
  }
  .one .tk-tab-close:disabled {
    opacity: 0.35;
  }
  .rows {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  .result {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-code);
  }
  .fill {
    flex: 1;
    min-height: 0;
    padding: 0 16px;
    overflow: hidden;
  }
  .fill p,
  .failure p {
    margin: 0;
  }
  .why {
    color: var(--text-tertiary);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .wait {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .spin {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border-subtle);
    border-top-color: var(--accent-line);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .failure {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
    padding: 10px 12px;
    overflow: auto;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .wrong {
    color: var(--danger);
  }
  .where {
    color: var(--text-tertiary);
    font-size: 11px;
    white-space: normal;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-decoration: underline;
  }
  .link:hover {
    color: var(--text-primary);
  }
  .tk-sel {
    user-select: text;
    -webkit-user-select: text;
  }
  .none {
    position: absolute;
    inset: 40px 0 auto;
    margin: 0;
    color: var(--text-tertiary);
    text-align: center;
    pointer-events: none;
  }
</style>
