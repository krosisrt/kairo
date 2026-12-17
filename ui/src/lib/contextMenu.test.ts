import { describe, it, expect, vi } from 'vitest';

const made: unknown[] = [];
const shownAt: unknown[] = [];
vi.mock('@tauri-apps/api/menu', () => ({
  Menu: { new: vi.fn(async (o: { items: unknown[] }) => {
    made.push(o.items);
    return { popup: vi.fn(async (at?: unknown) => { shownAt.push(at); }), close: vi.fn(async () => {}) };
  }) },
}));
vi.mock('@tauri-apps/api/dpi', () => ({ LogicalPosition: class { constructor(public x: number, public y: number) {} } }));

const { showContextMenu, BELOW_AT } = await import('./contextMenu');

describe('native menus', () => {
  it('opens a little below the point, so the pointer is not on the first item (OCU-54)', async () => {
    await showContextMenu([{ label: 'Cut', action: () => {} }], { x: 100, y: 200 });
    expect(BELOW_AT).toBeGreaterThan(0);
    expect(shownAt.at(-1)).toMatchObject({ x: 100, y: 200 + BELOW_AT });
  });

  it('an entry with `checked` becomes a check item (ticked or not); others stay plain', async () => {
    await showContextMenu([
      { label: 'Follow the Notes (Dark)', checked: true, action: () => {} },
      { label: 'Light', checked: false, action: () => {} },
      { label: 'Plain', action: () => {} },
    ]);
    const items = made.at(-1) as Record<string, unknown>[];
    expect(items[0]).toMatchObject({ text: 'Follow the Notes (Dark)', checked: true });
    expect(items[1]).toMatchObject({ text: 'Light', checked: false });
    expect('checked' in items[2]).toBe(false);
  });
});
