/**
 * Kairo's icons: Lucide's drawings, from the one package `lucide` (the sessions' too, sessions/lib/
 * Icon.svelte), as components: `<Eye size={13} />`. Imported one by one, so that only these are in the
 * bundle. The names are the ones Kairo has always used; Lucide has renamed some since.
 */
import type { Component } from 'svelte';
import type { SVGAttributes } from 'svelte/elements';
import LucideSvg, { type IconNode } from './LucideSvg.svelte';
import arrowLeftRightNode from 'lucide/dist/esm/icons/arrow-left-right.mjs';
import bellNode from 'lucide/dist/esm/icons/bell.mjs';
import unplugNode from 'lucide/dist/esm/icons/unplug.mjs';
import arrowDownNode from 'lucide/dist/esm/icons/arrow-down.mjs';
import databaseNode from 'lucide/dist/esm/icons/database.mjs';
import folderTreeNode from 'lucide/dist/esm/icons/folder-tree.mjs';
import libraryNode from 'lucide/dist/esm/icons/library.mjs';
import squareTerminalNode from 'lucide/dist/esm/icons/square-terminal.mjs';
import playNode from 'lucide/dist/esm/icons/play.mjs';
import arrowUpNode from 'lucide/dist/esm/icons/arrow-up.mjs';
import bracesNode from 'lucide/dist/esm/icons/braces.mjs';
import chartNoAxesColumnNode from 'lucide/dist/esm/icons/chart-no-axes-column.mjs';
import checkNode from 'lucide/dist/esm/icons/check.mjs';
import chevronDownNode from 'lucide/dist/esm/icons/chevron-down.mjs';
import chevronLeftNode from 'lucide/dist/esm/icons/chevron-left.mjs';
import chevronRightNode from 'lucide/dist/esm/icons/chevron-right.mjs';
import chevronUpNode from 'lucide/dist/esm/icons/chevron-up.mjs';
import circleAlertNode from 'lucide/dist/esm/icons/circle-exclamation-point.mjs';
import circleArrowDownNode from 'lucide/dist/esm/icons/circle-arrow-down.mjs';
import columns3Node from 'lucide/dist/esm/icons/columns-3.mjs';
import copyNode from 'lucide/dist/esm/icons/copy.mjs';
import downloadNode from 'lucide/dist/esm/icons/download.mjs';
import eraserNode from 'lucide/dist/esm/icons/eraser.mjs';
import eyeNode from 'lucide/dist/esm/icons/eye.mjs';
import eyeOffNode from 'lucide/dist/esm/icons/eye-off.mjs';
import fileNode from 'lucide/dist/esm/icons/file.mjs';
import filePenNode from 'lucide/dist/esm/icons/file-pen.mjs';
import filePlusNode from 'lucide/dist/esm/icons/file-plus.mjs';
import fileTextNode from 'lucide/dist/esm/icons/file-text.mjs';
import folderNode from 'lucide/dist/esm/icons/folder.mjs';
import folderCogNode from 'lucide/dist/esm/icons/folder-cog.mjs';
import folderOpenNode from 'lucide/dist/esm/icons/folder-open.mjs';
import folderPlusNode from 'lucide/dist/esm/icons/folder-plus.mjs';
import funnelNode from 'lucide/dist/esm/icons/funnel.mjs';
import gitCompareNode from 'lucide/dist/esm/icons/git-compare.mjs';
import highlighterNode from 'lucide/dist/esm/icons/highlighter.mjs';
import imageDownNode from 'lucide/dist/esm/icons/image-down.mjs';
import infoNode from 'lucide/dist/esm/icons/info.mjs';
import gripVerticalNode from 'lucide/dist/esm/icons/grip-vertical.mjs';
import tagNode from 'lucide/dist/esm/icons/tag.mjs';
import serverNode from 'lucide/dist/esm/icons/server.mjs';
import keyRoundNode from 'lucide/dist/esm/icons/key-round.mjs';
import listCollapseNode from 'lucide/dist/esm/icons/list-collapse.mjs';
import listTreeNode from 'lucide/dist/esm/icons/list-tree.mjs';
import lockNode from 'lucide/dist/esm/icons/lock.mjs';
import logsNode from 'lucide/dist/esm/icons/logs.mjs';
import mapNode from 'lucide/dist/esm/icons/map.mjs';
import minusNode from 'lucide/dist/esm/icons/minus.mjs';
import moonNode from 'lucide/dist/esm/icons/moon.mjs';
import moreHorizontalNode from 'lucide/dist/esm/icons/ellipsis.mjs';
import paletteNode from 'lucide/dist/esm/icons/palette.mjs';
import circleQuestionMarkNode from 'lucide/dist/esm/icons/circle-question-mark.mjs';
import panelLeftNode from 'lucide/dist/esm/icons/panel-left.mjs';
import panelRightNode from 'lucide/dist/esm/icons/panel-right.mjs';
import pencilNode from 'lucide/dist/esm/icons/pencil.mjs';
import pinNode from 'lucide/dist/esm/icons/pin.mjs';
import plusNode from 'lucide/dist/esm/icons/plus.mjs';
import refreshCwNode from 'lucide/dist/esm/icons/refresh-cw.mjs';
import regexNode from 'lucide/dist/esm/icons/regex.mjs';
import replaceNode from 'lucide/dist/esm/icons/replace.mjs';
import replaceAllNode from 'lucide/dist/esm/icons/replace-all.mjs';
import rows3Node from 'lucide/dist/esm/icons/rows-3.mjs';
import saveNode from 'lucide/dist/esm/icons/save.mjs';
import saveAllNode from 'lucide/dist/esm/icons/save-all.mjs';
import scanNode from 'lucide/dist/esm/icons/scan.mjs';
import scrollTextNode from 'lucide/dist/esm/icons/scroll-text.mjs';
import searchNode from 'lucide/dist/esm/icons/search.mjs';
import settingsNode from 'lucide/dist/esm/icons/settings.mjs';
import settings2Node from 'lucide/dist/esm/icons/settings-2.mjs';
import sigmaNode from 'lucide/dist/esm/icons/sigma.mjs';
import squareNode from 'lucide/dist/esm/icons/square.mjs';
import stretchHorizontalNode from 'lucide/dist/esm/icons/stretch-horizontal.mjs';
import sunNode from 'lucide/dist/esm/icons/sun.mjs';
import table2Node from 'lucide/dist/esm/icons/table-2.mjs';
import textCursorNode from 'lucide/dist/esm/icons/text-cursor.mjs';
import textSelectNode from 'lucide/dist/esm/icons/square-dashed-text.mjs';
import triangleAlertNode from 'lucide/dist/esm/icons/triangle-exclamation-point.mjs';
import wrapTextNode from 'lucide/dist/esm/icons/text-wrap.mjs';
import tabWidthNode from 'lucide/dist/esm/icons/arrow-right-to-line.mjs';
import wrenchNode from 'lucide/dist/esm/icons/wrench.mjs';
import keyboardNode from 'lucide/dist/esm/icons/keyboard.mjs';
import undo2Node from 'lucide/dist/esm/icons/undo-2.mjs';
import xNode from 'lucide/dist/esm/icons/x.mjs';
import zoomOutNode from 'lucide/dist/esm/icons/zoom-out.mjs';
import workflowNode from 'lucide/dist/esm/icons/workflow.mjs';

export interface IconProps extends SVGAttributes<SVGSVGElement> {
  size?: number | string;
  color?: string;
  strokeWidth?: number | string;
}
export type Icon = Component<IconProps>;

/** The props are handed on as they are, getters included: they stay reactive. */
const icon = (name: string, node: IconNode): Icon =>
  ((internals, props) =>
    LucideSvg(internals, Object.defineProperties({ name, node }, Object.getOwnPropertyDescriptors(props)))) as Icon;

export const ArrowDown = icon('arrow-down', arrowDownNode);
export const ArrowUp = icon('arrow-up', arrowUpNode);
export const Braces = icon('braces', bracesNode);
export const ChartNoAxesColumn = icon('chart-no-axes-column', chartNoAxesColumnNode);
export const Check = icon('check', checkNode);
export const ChevronDown = icon('chevron-down', chevronDownNode);
export const ChevronLeft = icon('chevron-left', chevronLeftNode);
export const ChevronRight = icon('chevron-right', chevronRightNode);
export const ChevronUp = icon('chevron-up', chevronUpNode);
export const CircleAlert = icon('circle-exclamation-point', circleAlertNode);
export const CircleArrowDown = icon('circle-arrow-down', circleArrowDownNode);
export const Columns3 = icon('columns-3', columns3Node);
export const Copy = icon('copy', copyNode);
export const Download = icon('download', downloadNode);
export const Eraser = icon('eraser', eraserNode);
export const Eye = icon('eye', eyeNode);
export const EyeOff = icon('eye-off', eyeOffNode);
export const File = icon('file', fileNode);
export const FilePen = icon('file-pen', filePenNode);
export const FilePlus = icon('file-plus', filePlusNode);
export const FileText = icon('file-text', fileTextNode);
export const Folder = icon('folder', folderNode);
export const FolderCog = icon('folder-cog', folderCogNode);
export const FolderOpen = icon('folder-open', folderOpenNode);
export const FolderPlus = icon('folder-plus', folderPlusNode);
export const Funnel = icon('funnel', funnelNode);
export const GitCompare = icon('git-compare', gitCompareNode);
export const Highlighter = icon('highlighter', highlighterNode);
export const ImageDown = icon('image-down', imageDownNode);
export const Info = icon('info', infoNode);
export const KeyRound = icon('key-round', keyRoundNode);
export const ListCollapse = icon('list-collapse', listCollapseNode);
export const ListTree = icon('list-tree', listTreeNode);
export const Lock = icon('lock', lockNode);
export const ArrowLeftRight = icon('arrow-left-right', arrowLeftRightNode);
export const Bell = icon('bell', bellNode);
export const Unplug = icon('unplug', unplugNode);
export const Logs = icon('logs', logsNode);
export const Map = icon('map', mapNode);
export const Minus = icon('minus', minusNode);
export const Moon = icon('moon', moonNode);
export const MoreHorizontal = icon('ellipsis', moreHorizontalNode);
export const Palette = icon('palette', paletteNode);
export const CircleQuestionMark = icon('circle-question-mark', circleQuestionMarkNode);
export const PanelLeft = icon('panel-left', panelLeftNode);
export const PanelRight = icon('panel-right', panelRightNode);
export const Pencil = icon('pencil', pencilNode);
export const Pin = icon('pin', pinNode);
export const Plus = icon('plus', plusNode);
export const RefreshCw = icon('refresh-cw', refreshCwNode);
export const Regex = icon('regex', regexNode);
export const Replace = icon('replace', replaceNode);
export const ReplaceAll = icon('replace-all', replaceAllNode);
export const Rows3 = icon('rows-3', rows3Node);
export const Save = icon('save', saveNode);
export const SaveAll = icon('save-all', saveAllNode);
export const Scan = icon('scan', scanNode);
export const ScrollText = icon('scroll-text', scrollTextNode);
export const Search = icon('search', searchNode);
export const Settings = icon('settings', settingsNode);
export const Settings2 = icon('settings-2', settings2Node);
export const Sigma = icon('sigma', sigmaNode);
export const Square = icon('square', squareNode);
export const StretchHorizontal = icon('stretch-horizontal', stretchHorizontalNode);
export const Sun = icon('sun', sunNode);
export const Table2 = icon('table-2', table2Node);
export const TextCursor = icon('text-cursor', textCursorNode);
export const TextSelect = icon('square-dashed-text', textSelectNode);
export const TriangleAlert = icon('triangle-exclamation-point', triangleAlertNode);
export const WrapText = icon('text-wrap', wrapTextNode);
export const TabWidth = icon('arrow-right-to-line', tabWidthNode);
export const Wrench = icon('wrench', wrenchNode);
export const Database = icon('database', databaseNode);
export const FolderTree = icon('folder-tree', folderTreeNode);
export const SquareTerminal = icon('square-terminal', squareTerminalNode);
export const GripVertical = icon('grip-vertical', gripVerticalNode);
export const Tag = icon('tag', tagNode);
export const Server = icon('server', serverNode);
export const Library = icon('library', libraryNode);
export const Play = icon('play', playNode);
export const Keyboard = icon('keyboard', keyboardNode);
export const Undo2 = icon('undo-2', undo2Node);
export const X = icon('x', xNode);
export const ZoomOut = icon('zoom-out', zoomOutNode);

// Lucide 1 no longer has the first, and draws the second differently: as Kairo has them.
export const ArchiveRestore = icon('archive-restore', [
  ['rect', { width: '20', height: '5', x: '2', y: '3', rx: '1' }],
  ['path', { d: 'M4 8v11a2 2 0 0 0 2 2h2' }],
  ['path', { d: 'M20 8v11a2 2 0 0 1-2 2h-2' }],
  ['path', { d: 'm9 15 3-3 3 3' }],
  ['path', { d: 'M12 12v9' }],
]);
export const Workflow = icon('workflow', workflowNode);
export const CircleCheck = icon('circle-check', [
  ['circle', { cx: '12', cy: '12', r: '10' }],
  ['path', { d: 'm9 12 2 2 4-4' }],
]);
