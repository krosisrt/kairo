<script lang="ts">
  /** The app's own icons (the bars, the tab strip, the settings sidebar; theme-kit §4c): Lucide, as Kairo's (owner, 2026-11-27: "be consistent with the
   *  icons"), drawn at Kairo's 14 px. Single icons by path, so the main bundle stays small. */
  import PanelLeft from 'lucide/dist/esm/icons/panel-left.mjs';
  import Search from 'lucide/dist/esm/icons/search.mjs';
  import Columns2 from 'lucide/dist/esm/icons/columns-2.mjs';
  import Rows2 from 'lucide/dist/esm/icons/rows-2.mjs';
  import RadioTower from 'lucide/dist/esm/icons/radio-tower.mjs';
  import Zap from 'lucide/dist/esm/icons/zap.mjs';
  import FileText from 'lucide/dist/esm/icons/file-text.mjs';
  import Settings from 'lucide/dist/esm/icons/settings.mjs';
  import Minus from 'lucide/dist/esm/icons/minus.mjs';
  import Square from 'lucide/dist/esm/icons/square.mjs';
  import X from 'lucide/dist/esm/icons/x.mjs';
  import Funnel from 'lucide/dist/esm/icons/funnel.mjs';
  import Plus from 'lucide/dist/esm/icons/plus.mjs';
  import ChevronUp from 'lucide/dist/esm/icons/chevron-up.mjs';
  import ChevronDown from 'lucide/dist/esm/icons/chevron-down.mjs';
  import ArrowUp from 'lucide/dist/esm/icons/arrow-up.mjs';
  import ArrowDown from 'lucide/dist/esm/icons/arrow-down.mjs';
  import Circle from 'lucide/dist/esm/icons/circle.mjs';
  import CircleDot from 'lucide/dist/esm/icons/circle-dot.mjs';
  import CircleDotDashed from 'lucide/dist/esm/icons/circle-dot-dashed.mjs';
  import Palette from 'lucide/dist/esm/icons/palette.mjs';
  import Highlighter from 'lucide/dist/esm/icons/highlighter.mjs';
  import KeyRound from 'lucide/dist/esm/icons/key-round.mjs';
  import FileCog from 'lucide/dist/esm/icons/file-cog.mjs';
  import Info from 'lucide/dist/esm/icons/info.mjs';
  import SquareTerminal from 'lucide/dist/esm/icons/square-terminal.mjs';
  import ArrowLeftRight from 'lucide/dist/esm/icons/arrow-left-right.mjs';
  import Ellipsis from 'lucide/dist/esm/icons/ellipsis.mjs';
  import FolderOpen from 'lucide/dist/esm/icons/folder-open.mjs';
  import RefreshCw from 'lucide/dist/esm/icons/refresh-cw.mjs';
  import Settings2 from 'lucide/dist/esm/icons/settings-2.mjs';
  import Bell from 'lucide/dist/esm/icons/bell.mjs';
  import Play from 'lucide/dist/esm/icons/play.mjs';
  import Unplug from 'lucide/dist/esm/icons/unplug.mjs';
  import PlugZap from 'lucide/dist/esm/icons/plug-zap.mjs';
  import Library from 'lucide/dist/esm/icons/library.mjs';
  import Keyboard from 'lucide/dist/esm/icons/keyboard.mjs';
  import Pencil from 'lucide/dist/esm/icons/pencil.mjs';
  import Lock from 'lucide/dist/esm/icons/lock.mjs';
  import LockOpen from 'lucide/dist/esm/icons/lock-open.mjs';
  import Download from 'lucide/dist/esm/icons/download.mjs';
  import ChevronRight from 'lucide/dist/esm/icons/chevron-right.mjs';
  import Pause from 'lucide/dist/esm/icons/pause.mjs';
  import Trash from 'lucide/dist/esm/icons/trash.mjs';
  import FolderSearch from 'lucide/dist/esm/icons/folder-search.mjs';
  import ScrollText from 'lucide/dist/esm/icons/scroll-text.mjs';
  import Save from 'lucide/dist/esm/icons/save.mjs';
  import RotateCcw from 'lucide/dist/esm/icons/rotate-ccw.mjs';
  import CircleArrowDown from 'lucide/dist/esm/icons/circle-arrow-down.mjs';
  import Database from 'lucide/dist/esm/icons/database.mjs';
  import Table2 from 'lucide/dist/esm/icons/table-2.mjs';
  import Eye from 'lucide/dist/esm/icons/eye.mjs';
  import History from 'lucide/dist/esm/icons/rotate-ccw-clock.mjs';
  import Scan from 'lucide/dist/esm/icons/scan.mjs';
  import ZoomIn from 'lucide/dist/esm/icons/zoom-in.mjs';
  import ZoomOut from 'lucide/dist/esm/icons/zoom-out.mjs';
  import Rows3 from 'lucide/dist/esm/icons/rows-3.mjs';
  import Columns3 from 'lucide/dist/esm/icons/columns-3.mjs';
  import Workflow from 'lucide/dist/esm/icons/workflow.mjs';
  import PanelRight from 'lucide/dist/esm/icons/panel-right.mjs';
  import ArrowUpRight from 'lucide/dist/esm/icons/arrow-up-right.mjs';
  import TriangleAlert from 'lucide/dist/esm/icons/triangle-exclamation-point.mjs';

  const nodes = {
    sidebar: PanelLeft,
    search: Search,
    split: Columns2,
    splitDown: Rows2,
    broadcast: RadioTower,
    macros: Zap,
    logs: FileText,
    settings: Settings,
    minimize: Minus,
    maximize: Square,
    close: X,
    plus: Plus,
    up: ChevronUp,
    down: ChevronDown,
    moveUp: ArrowUp,
    moveDown: ArrowDown,
    // Broadcast: left out, included, some of a tab's panes.
    off: Circle,
    on: CircleDot,
    some: CircleDotDashed,
    // The settings sidebar (theme-kit §4a); General as Kairo's (settings-2).
    general: Settings2,
    appearance: Palette,
    highlight: Highlighter,
    secrets: KeyRound,
    sshconfig: FileCog,
    about: Info,
    // A host's details (STYLE.md: info), a local shell (square-terminal).
    info: Info,
    terminal: SquareTerminal,
    // Tunnels (SKEIN-23): the section and a host's mark; a row's menu.
    tunnel: ArrowLeftRight,
    more: Ellipsis,
    // The Files panel (SKEIN-24).
    files: FolderOpen,
    refresh: RefreshCw,
    // Triggers: a tab whose rule acted, the editor's sound preview.
    bell: Bell,
    play: Play,
    // The title bar (SKEIN-44): sessions that dropped.
    unplug: Unplug,
    reconnect: PlugZap,
    // The Library (SKEIN-30): its button on the bars, its header; Insert,
    // Edit, a secret, a folded group.
    library: Library,
    type: Keyboard,
    edit: Pencil,
    lock: Lock,
    right: ChevronRight,
    // The log browser (SKEIN-53): replay's pause and start again, a session's text, its files
    // in Finder, delete.
    pause: Pause,
    restart: RotateCcw,
    text: ScrollText,
    reveal: FolderSearch,
    trash: Trash,
    // The title bar's chip for a new version (SKEIN-57; Kairo's circle-arrow-down).
    update: CircleArrowDown,
    // Query tabs (SKEIN-68): what it is, its history, a statement that failed.
    database: Database,
    history: History,
    alert: TriangleAlert,
    stop: Square,
    queries: ScrollText,
    save: Save,
    unlocked: LockOpen,
    export: Download,
    // What a database holds: a table, a view.
    table: Table2,
    // The sides of a database tab, one row read as a record, and where a foreign key leads.
    query: SquareTerminal,
    rows: Rows3,
    structure: Columns3,
    relations: Workflow,
    record: PanelRight,
    follow: ArrowUpRight,
    filter: Funnel,
    view: Eye,
    // The drawing of its relations; the whole of it in view is a preview's icon too.
    zoomIn: ZoomIn,
    zoomOut: ZoomOut,
    fit: Scan,
  } as const;

  let { name, size = 14, strokeWidth = 2 }: { name: keyof typeof nodes; size?: number; strokeWidth?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width={strokeWidth}
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#each nodes[name] as [tag, attrs], i (i)}
    <svelte:element this={tag} {...attrs} />
  {/each}
</svg>
