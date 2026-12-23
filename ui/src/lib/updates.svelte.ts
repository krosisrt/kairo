/**
 * Updates (OCU-56): where the update dialog is, and the new version the title bar's chip offers.
 * The backend finds, downloads and installs (src-tauri/src/updates.rs); `UpdateDialog.svelte`,
 * mounted once in each document window, draws `updates.step`.
 *
 * The dialog opens from Kairo › Check for Updates… (a check runs first) or from the chip (the
 * update is known already). Install and Restart downloads and installs, then restarts the way
 * Quit exits: each window is asked about its unsaved changes first, and one that cancels leaves
 * the update installed for the next start.
 */
import {
  appVersion,
  onMenuCheckUpdates,
  onRestartCancelled,
  onUpdateAvailable,
  onUpdateInstalling,
  onUpdateProgress,
  updateCheck,
  updateInstall,
  updateRestart,
  updateSystem,
  type UpdateInfo,
} from './tauri';

export type UpdateStep =
  | { kind: 'closed' }
  | { kind: 'checking' }
  /** Nothing newer: `version` is the one running. */
  | { kind: 'latest'; version: string }
  | { kind: 'available'; info: UpdateInfo }
  /** `total` is null when the server did not say how much is coming. */
  | { kind: 'downloading'; info: UpdateInfo; downloaded: number; total: number | null }
  | { kind: 'installing'; info: UpdateInfo }
  /** Installed; the windows are being asked about unsaved changes before the restart. */
  | { kind: 'restarting'; info: UpdateInfo }
  /** Installed, but a window kept its unsaved changes: the new version starts next time. */
  | { kind: 'installed'; info: UpdateInfo }
  | { kind: 'error'; title: string; message: string };

const MB = 1024 * 1024;

/** "Downloading 4.2 of 18.4 MB", or "Downloading 4.2 MB" when the size is not known. */
export function downloadText(downloaded: number, total: number | null): string {
  const mb = (n: number) => (n / MB).toFixed(1);
  return total ? `Downloading ${mb(downloaded)} of ${mb(total)} MB` : `Downloading ${mb(downloaded)} MB`;
}

/** How far a download is, 0 to 1 (0 when the size is not known). */
export function downloadFraction(downloaded: number, total: number | null): number {
  return total ? Math.min(1, downloaded / total) : 0;
}

/** A command's failure, as the page shows it. */
const messageOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

class UpdateStore {
  step = $state<UpdateStep>({ kind: 'closed' });
  /** The new version the daily check found, for the title bar's chip: null once the dialog
   *  installs it or the user puts it off (Later), until the next launch's check finds it again. */
  offered = $state<UpdateInfo | null>(null);
  /** Which check is current: one closed (Cancel, Escape) or overtaken is ignored when it ends. */
  private checkId = 0;

  /** The update is on its way in: the dialog cannot be closed. */
  get busy(): boolean {
    const k = this.step.kind;
    return k === 'downloading' || k === 'installing' || k === 'restarting';
  }

  /** Kairo › Check for Updates…: ask now. While an update installs, the dialog stays as it is. */
  async check(): Promise<void> {
    if (this.busy) return;
    const id = ++this.checkId;
    this.step = { kind: 'checking' };
    try {
      // The bundle's version, as the updater compared it.
      const [info, version] = await Promise.all([updateCheck(), appVersion()]);
      if (id !== this.checkId || this.step.kind !== 'checking') return;
      this.step = info ? { kind: 'available', info } : { kind: 'latest', version };
    } catch (e) {
      if (id !== this.checkId || this.step.kind !== 'checking') return;
      this.step = { kind: 'error', title: 'Kairo could not check for updates.', message: messageOf(e) };
    }
  }

  /** The chip: the dialog with the update it offers, without a new check. */
  showOffered(): void {
    if (this.busy || !this.offered) return;
    this.step = { kind: 'available', info: this.offered };
  }

  /** Later, OK, Cancel or Escape. Later puts the offered update off, so its chip goes too. */
  close(): void {
    if (this.busy) return;
    // One the system installs (Linux) keeps its chip: it is there until Kairo is closed.
    if (this.step.kind === 'available' && !this.step.info.waits) this.offered = null;
    this.step = { kind: 'closed' };
  }

  /** Install and Restart. */
  async install(): Promise<void> {
    if (this.step.kind !== 'available' || this.step.info.waits) return;
    const info = this.step.info;
    this.offered = null;
    this.step = { kind: 'downloading', info, downloaded: 0, total: null };
    try {
      await updateInstall();
    } catch (e) {
      this.step = { kind: 'error', title: `Kairo ${info.version} could not be installed.`, message: messageOf(e) };
      return;
    }
    // The dialog steps aside while the windows ask about unsaved changes (in the app's own dialog).
    this.step = { kind: 'restarting', info };
    try {
      await updateRestart();
    } catch {
      this.step = { kind: 'installed', info };
    }
  }

  /** `update-progress`. */
  progress(downloaded: number, total: number | null): void {
    if (this.step.kind === 'downloading') this.step = { ...this.step, downloaded, total };
  }

  /** `update-installing`: the download is complete. */
  installing(): void {
    if (this.step.kind === 'downloading') this.step = { kind: 'installing', info: this.step.info };
  }

  /** `restart-cancelled`: a window kept its unsaved changes. */
  restartCancelled(): void {
    if (this.step.kind === 'restarting') this.step = { kind: 'installed', info: this.step.info };
  }

  /** `update-available`: the daily check found a new version. */
  available(info: UpdateInfo): void {
    this.offered = info;
  }

  /** Hear the backend; returns what stops it. */
  async listen(): Promise<() => void> {
    const offs = [
      await onUpdateAvailable((info) => this.available(info)),
      await onMenuCheckUpdates(() => void this.check()),
      await onUpdateProgress((p) => this.progress(p.downloaded, p.total)),
      await onUpdateInstalling(() => this.installing()),
      await onRestartCancelled(() => this.restartCancelled()),
    ];
    // Linux: a window that opens asks once; the backend tells it again every ten minutes.
    void updateSystem().then((s) => { if (s?.update) this.available(s.update); }).catch(() => {});
    return () => offs.forEach((off) => off());
  }
}

/** One per window. */
export const updates = new UpdateStore();
