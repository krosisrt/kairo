import { describe, expect, it, vi } from 'vitest';
import { statusChips, statusMenu, type StatusActions, type StatusState } from './statusChips';
import type { MenuEntry } from './contextMenu';

const none: StatusState = { newLines: [], unsaved: [], gone: [] };
const labels = (m: MenuEntry[]) => m.map((e) => (typeof e === 'object' && 'label' in e ? e.label : e));
const actions = (): StatusActions => ({ openLog: vi.fn(), open: vi.fn(), saveAll: vi.fn(), stopFollowing: vi.fn(), removeFolder: vi.fn() });

describe('the title bar status chips (OCU-50)', () => {
  it('shows nothing while nothing needs you', () => {
    expect(statusChips(none)).toEqual([]);
  });

  it('shows gone (amber), updated logs (accent), unsaved (quiet), in that order, with counts and names', () => {
    const chips = statusChips({
      newLines: [{ path: '/l/app.log', lines: 12 }, { path: '/l/web.log', lines: 1 }],
      unsaved: ['/n/notes.md', 'untitled:1/draft.txt'],
      gone: [{ path: '/l/old.log', kind: 'file' }, { path: '/data/logs', kind: 'folder' }],
    });
    expect(chips.map((c) => [c.kind, c.tone, c.full, c.short, c.count])).toEqual([
      ['gone', 'amber', '2 missing', '2', 2],
      ['follow', 'accent', '2 logs updated', '2', 2],
      ['unsaved', 'quiet', '2 unsaved', '2', 2],
    ]);
    expect(chips[0].title).toBe('Gone: old.log (followed file), logs (indexed folder)');
    expect(chips[1].title).toBe('New lines: app.log (12), web.log (1)');
    expect(chips[2].title).toBe('Unsaved: notes.md, draft.txt');
  });

  it('says one log in the singular', () => {
    expect(statusChips({ ...none, newLines: [{ path: '/a.log', lines: 3 }] })[0].full).toBe('1 log updated');
  });

  it('opens one chip’s menu: each thing, and what it does', () => {
    const s: StatusState = {
      newLines: [{ path: '/l/app.log', lines: 1 }],
      unsaved: ['/n/notes.md'],
      gone: [{ path: '/l/old.log', kind: 'file' }, { path: '/data/logs', kind: 'folder' }],
    };
    const a = actions();
    const follow = statusMenu(['follow'], s, a);
    expect(labels(follow)).toEqual(['app.log — 1 new line']);
    (follow[0] as { action: () => void }).action();
    expect(a.openLog).toHaveBeenCalledWith('/l/app.log');

    const unsaved = statusMenu(['unsaved'], s, a);
    expect(labels(unsaved)).toEqual(['notes.md', 'separator', 'Save All']);
    (unsaved[2] as { action: () => void }).action();
    expect(a.saveAll).toHaveBeenCalled();

    const gone = statusMenu(['gone'], s, a);
    expect(labels(gone)).toEqual(['old.log — Stop Following', 'logs — Remove from Index']);
    (gone[0] as { action: () => void }).action();
    (gone[1] as { action: () => void }).action();
    expect(a.stopFollowing).toHaveBeenCalledWith('/l/old.log');
    expect(a.removeFolder).toHaveBeenCalledWith('/data/logs');
  });

  it('opens the merged chip’s menu: every kind under its heading, in the chips’ order', () => {
    const s: StatusState = { newLines: [{ path: '/a.log', lines: 2 }], unsaved: ['/b.md'], gone: [] };
    const m = statusMenu(['follow', 'unsaved'], s, actions());
    expect(labels(m)).toEqual(['New Lines', 'a.log — 2 new lines', 'separator', 'Unsaved', 'b.md', 'separator', 'Save All']);
    // Headings are greyed.
    expect((m[0] as { enabled?: boolean }).enabled).toBe(false);
  });
});
