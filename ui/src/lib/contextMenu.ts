/**
 * Native context menus (a real macOS menu: keyboard navigation, never clipped
 * by a narrow column), described as plain data.
 */
import { Menu, type CheckMenuItemOptions, type MenuItemOptions, type PredefinedMenuItemOptions, type SubmenuOptions } from '@tauri-apps/api/menu';
import { LogicalPosition } from '@tauri-apps/api/dpi';

export type MenuEntry =
  /** `checked` (true or false) makes it a check item: one of a set of choices, ticked or not. */
  | { label: string; action: () => void; enabled?: boolean; accelerator?: string; checked?: boolean }
  | { label: string; submenu: MenuEntry[]; enabled?: boolean }
  /** The system's own item, acting on whatever has the focus (an editor's text). */
  | { predefined: 'Cut' | 'Copy' | 'Paste' | 'SelectAll' }
  | 'separator';

type NativeItem = MenuItemOptions | CheckMenuItemOptions | SubmenuOptions | PredefinedMenuItemOptions;

function toNative(entries: MenuEntry[]): NativeItem[] {
  // Drop separators at either end or next to each other — conditional items
  // otherwise leave stray lines behind.
  const out: NativeItem[] = [];
  for (const e of entries) {
    if (e === 'separator') {
      if (out.length && !isSeparator(out[out.length - 1])) out.push({ item: 'Separator' });
    } else if ('predefined' in e) {
      out.push({ item: e.predefined });
    } else if ('submenu' in e) {
      out.push({ text: e.label, enabled: (e.enabled ?? true) && e.submenu.length > 0, items: toNative(e.submenu) });
    } else {
      const item = { text: e.label, enabled: e.enabled ?? true, accelerator: e.accelerator, action: () => e.action() };
      out.push(e.checked === undefined ? item : { ...item, checked: e.checked });
    }
  }
  while (out.length && isSeparator(out[out.length - 1])) out.pop();
  return out;
}

const isSeparator = (i: NativeItem) => 'item' in i && i.item === 'Separator';

/**
 * How far below `at` a menu opens (OCU-54). muda pops a menu up knowing nothing of the click that
 * opened it, so that click's release chooses the item under the pointer. Opened at the pointer,
 * the first item was under it: a right-click held until the menu showed ran it (Cut, in the
 * editor). Three points down, the pointer rests on the menu's top margin instead.
 */
export const BELOW_AT = 3;

/**
 * The menu shown last. Kept until the next one opens rather than closed when
 * `popup` returns: an item's action can arrive just after that.
 */
let previous: Menu | null = null;

/**
 * Show a menu at a point in the window (CSS pixels): the pointer's, for a right-click, or below a
 * control. Without one, at the pointer as muda places it (the first item under it, see BELOW_AT).
 */
export async function showContextMenu(entries: MenuEntry[], at?: { x: number; y: number }): Promise<void> {
  // UI screenshot runs only (main.ts): a script can't read or click a native menu.
  if (import.meta.env.VITE_UI_SHOTS) {
    const shots = (window as unknown as { __shots?: { menu?: MenuEntry[]; menuOnly?: boolean } }).__shots;
    if (shots) shots.menu = entries;
    if (shots?.menuOnly) return;
  }
  const menu = await Menu.new({ items: toNative(entries) });
  previous?.close().catch(() => {});
  previous = menu;
  await menu.popup(at ? new LogicalPosition(at.x, at.y + BELOW_AT) : undefined);
}
