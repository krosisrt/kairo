import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { UpdateInfo } from './tauri';

// The backend's events, as the page listens to them: the handler each one reaches.
const heard = new Map<string, (payload?: unknown) => void>();
const listener = (event: string) =>
  vi.fn(async (handler: (payload?: unknown) => void) => {
    heard.set(event, handler);
    return () => heard.delete(event);
  });
const emit = (event: string, payload?: unknown) => heard.get(event)?.(payload);

vi.mock('./tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./tauri')>()),
  updateCheck: vi.fn(),
  // The bundle's version: not version.ts's, which a test build made with --config keeps.
  appVersion: vi.fn(async () => '0.24.9'),
  updateInstall: vi.fn(),
  updateRestart: vi.fn(async () => {}),
  updateSystem: vi.fn(async () => ({ managed: false, update: null })),
  onUpdateAvailable: listener('update-available'),
  onMenuCheckUpdates: listener('menu-check-updates'),
  onUpdateProgress: listener('update-progress'),
  onUpdateInstalling: listener('update-installing'),
  onRestartCancelled: listener('restart-cancelled'),
}));

const tauri = await import('./tauri');
const { updates, downloadText, downloadFraction } = await import('./updates.svelte');

const info: UpdateInfo = { version: '0.24.0', current: '0.23.1', notes: 'Updates in place.\n\n- Faster.', date: '2026-12-17' };

/** A promise the test settles. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

let stop: () => void = () => {};
beforeEach(async () => {
  stop();
  updates.step = { kind: 'closed' };
  updates.offered = null;
  vi.mocked(tauri.updateCheck).mockReset();
  vi.mocked(tauri.updateInstall).mockReset();
  vi.mocked(tauri.updateRestart).mockClear();
  stop = await updates.listen();
});

describe('Check for Updates (OCU-56)', () => {
  it('checks, then shows the new version; Later closes it', async () => {
    const answer = deferred<UpdateInfo | null>();
    vi.mocked(tauri.updateCheck).mockReturnValue(answer.promise);
    emit('menu-check-updates');
    expect(updates.step).toEqual({ kind: 'checking' });
    answer.resolve(info);
    await vi.waitFor(() => expect(updates.step).toEqual({ kind: 'available', info }));
    // A check the user asked for shows its answer in the dialog, not in the title bar.
    expect(updates.offered).toBeNull();
    updates.close();
    expect(updates.step).toEqual({ kind: 'closed' });
  });

  it('says when this version is the latest', async () => {
    vi.mocked(tauri.updateCheck).mockResolvedValue(null);
    await updates.check();
    expect(updates.step).toEqual({ kind: 'latest', version: '0.24.9' });
  });

  it('says why a check failed', async () => {
    vi.mocked(tauri.updateCheck).mockRejectedValue('Could not fetch a valid release JSON from the remote');
    await updates.check();
    expect(updates.step).toEqual({
      kind: 'error',
      title: 'Kairo could not check for updates.',
      message: 'Could not fetch a valid release JSON from the remote',
    });
  });

  it('forgets a check cancelled while it ran', async () => {
    const answer = deferred<UpdateInfo | null>();
    vi.mocked(tauri.updateCheck).mockReturnValue(answer.promise);
    const done = updates.check();
    updates.close();
    answer.resolve(info);
    await done;
    expect(updates.step).toEqual({ kind: 'closed' });
  });
});

describe('the daily check’s offer (OCU-56)', () => {
  it('keeps the update for the chip, which opens the dialog with no new check', () => {
    emit('update-available', info);
    expect(updates.offered).toEqual(info);
    expect(updates.step).toEqual({ kind: 'closed' });
    updates.showOffered();
    expect(updates.step).toEqual({ kind: 'available', info });
    expect(tauri.updateCheck).not.toHaveBeenCalled();
  });

  it('is put off by Later: the chip goes until the next check finds it', () => {
    emit('update-available', info);
    updates.showOffered();
    updates.close();
    expect(updates.offered).toBeNull();
    expect(updates.step).toEqual({ kind: 'closed' });
  });
});

describe('Install and Restart (OCU-56)', () => {
  it('downloads with progress, installs, then restarts; a window that keeps its edits leaves it for the next start', async () => {
    const installed = deferred<void>();
    vi.mocked(tauri.updateInstall).mockReturnValue(installed.promise);
    emit('update-available', info);
    updates.showOffered();

    const done = updates.install();
    // The chip goes once the dialog installs.
    expect(updates.offered).toBeNull();
    expect(updates.step).toEqual({ kind: 'downloading', info, downloaded: 0, total: null });

    emit('update-progress', { downloaded: 4_404_019, total: 19_293_798 });
    expect(updates.step).toEqual({ kind: 'downloading', info, downloaded: 4_404_019, total: 19_293_798 });

    // While it comes in, the dialog cannot be closed, nor a new check started.
    updates.close();
    await updates.check();
    expect(updates.step.kind).toBe('downloading');
    expect(tauri.updateCheck).not.toHaveBeenCalled();

    emit('update-installing');
    expect(updates.step).toEqual({ kind: 'installing', info });
    // A late progress event does not take it back.
    emit('update-progress', { downloaded: 19_293_798, total: 19_293_798 });
    expect(updates.step).toEqual({ kind: 'installing', info });

    installed.resolve();
    await done;
    expect(tauri.updateRestart).toHaveBeenCalledTimes(1);
    expect(updates.step).toEqual({ kind: 'restarting', info });

    emit('restart-cancelled');
    expect(updates.step).toEqual({ kind: 'installed', info });
    updates.close();
    expect(updates.step).toEqual({ kind: 'closed' });
  });

  it('says why an update could not be installed', async () => {
    vi.mocked(tauri.updateInstall).mockRejectedValue('The signature could not be verified');
    updates.step = { kind: 'available', info };
    await updates.install();
    expect(updates.step).toEqual({
      kind: 'error',
      title: 'Kairo 0.24.0 could not be installed.',
      message: 'The signature could not be verified',
    });
    expect(tauri.updateRestart).not.toHaveBeenCalled();
  });

  it('ignores a cancelled restart it did not ask for', () => {
    emit('restart-cancelled');
    expect(updates.step).toEqual({ kind: 'closed' });
  });
});

describe('the download’s words', () => {
  it('in MB, to one decimal', () => {
    expect(downloadText(4_404_019, 19_293_798)).toBe('Downloading 4.2 of 18.4 MB');
    expect(downloadText(0, 19_293_798)).toBe('Downloading 0.0 of 18.4 MB');
    expect(downloadText(1_572_864, null)).toBe('Downloading 1.5 MB');
  });

  it('and how far it is', () => {
    expect(downloadFraction(5, 20)).toBe(0.25);
    expect(downloadFraction(30, 20)).toBe(1);
    expect(downloadFraction(5, null)).toBe(0);
  });
});

describe('a version the system installs (Linux, OCU-66)', () => {
  const waiting: UpdateInfo = { version: '1.0.1', current: '1.0.0', notes: '', date: null, waits: true };

  it('is offered by the chip, which stays after the dialog closes', () => {
    emit('update-available', waiting);
    updates.showOffered();
    expect(updates.step).toEqual({ kind: 'available', info: waiting });
    updates.close();
    expect(updates.step).toEqual({ kind: 'closed' });
    expect(updates.offered).toEqual(waiting);
  });

  it('is never installed from here', async () => {
    emit('update-available', waiting);
    updates.showOffered();
    await updates.install();
    expect(tauri.updateInstall).not.toHaveBeenCalled();
    expect(updates.step.kind).toBe('available');
  });

  it('is asked for when a window opens', async () => {
    stop();
    updates.offered = null;
    vi.mocked(tauri.updateSystem).mockResolvedValueOnce({ managed: true, update: waiting });
    stop = await updates.listen();
    await vi.waitFor(() => expect(updates.offered).toEqual(waiting));
  });
});
