import { describe, expect, it } from 'vitest';
import {
  SLACK,
  STATUS_LADDER,
  commandText,
  counts,
  elapsed,
  pathForms,
  pickStatus,
  readableOn,
  sessionChips,
  sshCommand,
  stateText,
  statusNeed,
  tildePath,
  whoOf,
  type StatusWidths,
} from './titleBar';
import { DEFAULT_PROMPT } from './notices';

describe('title bar: words', () => {
  it('drops the prompt before the command', () => {
    expect(commandText('deploy@staging-api-1:~/releases$ npm run build')).toBe('npm run build');
    expect(commandText('[root@db ~]# systemctl status nginx')).toBe('systemctl status nginx');
    expect(commandText('❯ cargo test')).toBe('cargo test');
    expect(commandText('make deploy')).toBe('make deploy');
    expect(commandText('~ ❯ cargo test')).toBe('cargo test');
    expect(commandText('➜ cargo test')).toBe('cargo test');
  });

  it('drops a prompt that is only ~, and keeps the command whole', () => {
    expect(commandText('~ sleep 4')).toBe('sleep 4');
    expect(commandText('user@web1 ~ sleep 4')).toBe('sleep 4');
    expect(commandText('(venv) ~ sleep 4')).toBe('sleep 4');
    expect(commandText('~ echo a > b')).toBe('echo a > b');
    expect(commandText('~ echo 100% done')).toBe('echo 100% done');
    // The ~ is the folder, the prompt's end comes after it.
    for (const p of ['~ ❯ ', '~  ❯ ', '~ > ', '~ $ ', 'user@web1 ~ $ ', '~ main ❯ ', '~ (main) > ']) {
      expect(commandText(`${p}ls -l`), p).toBe('ls -l');
    }
    // A ~ inside a command is the command's.
    expect(commandText('cp -r ~ /mnt/copy')).toBe('cp -r ~ /mnt/copy');
    expect(commandText('$ ls ~ /tmp')).toBe('ls ~ /tmp');
  });

  it("drops oh-my-zsh's default prompt, the folder with it", () => {
    expect(commandText('➜  ~ ls')).toBe('ls');
    expect(commandText('➜  src echo a > b')).toBe('echo a > b');
    expect(commandText('➜  src git:(main) make test')).toBe('make test');
    expect(commandText('(venv) ➜  src git:(main) ✗ git status')).toBe('git status');
    expect(commandText('   ')).toBe('');
  });

  it('uses the host\'s own prompt pattern, anchored or not', () => {
    expect(commandText('db1 >>> vacuum full', />>> $/)).toBe('vacuum full');
    expect(commandText('pg@db1:~$ ls', DEFAULT_PROMPT)).toBe('ls');
    // An escaped dollar at the end is the prompt's own character, not the line's end.
    expect(commandText('cost\\$ du -sh', /cost\\\$/)).toBe('du -sh');
  });

  it('splits user and host out of a target', () => {
    expect(whoOf('prod-db-1', 'postgres')).toEqual({ user: 'postgres', host: 'prod-db-1' });
    expect(whoOf('deploy@10.0.0.5:2222')).toEqual({ user: 'deploy', host: '10.0.0.5' });
    expect(whoOf('root@[fe80::1]:22')).toEqual({ user: 'root', host: 'fe80::1' });
    expect(whoOf('gitea')).toEqual({ user: '', host: 'gitea' });
  });

  it('gives the ssh command back', () => {
    expect(sshCommand('prod-db-1')).toBe('ssh prod-db-1');
    expect(sshCommand('deploy@10.0.0.5:2222')).toBe('ssh -p 2222 deploy@10.0.0.5');
    expect(sshCommand('root@[fe80::1]:22')).toBe('ssh -p 22 root@fe80::1');
  });

  it('writes the home folder as ~', () => {
    expect(tildePath('/home/deploy/releases/x', 'deploy')).toBe('~/releases/x');
    expect(tildePath('/Users/ana', 'ana')).toBe('~');
    expect(tildePath('/root/.ssh', 'root')).toBe('~/.ssh');
    expect(tildePath('/home/deployer/x', 'deploy')).toBe('/home/deployer/x');
    expect(tildePath('/var/log', '')).toBe('/var/log');
  });

  it('shortens a folder from the middle, then to its name', () => {
    expect(pathForms('~/releases/2026-12-15')).toEqual(['~/releases/2026-12-15', '~/…/2026-12-15', '2026-12-15']);
    expect(pathForms('/var/lib/postgresql/16/main')).toEqual(['/var/lib/postgresql/16/main', '/var/…/main', 'main']);
    expect(pathForms('/etc/nginx')).toEqual(['/etc/nginx', '/etc/nginx', 'nginx']);
    expect(pathForms('~')).toEqual(['~', '~', '~']);
    expect(pathForms('/')).toEqual(['/', '/', '/']);
  });

  it('writes the warn label in black or white, whichever reads', () => {
    expect(readableOn('#c43c3c')).toBe('#ffffff');
    // A lighter red has more contrast with black (5.3:1) than with white (4:1).
    expect(readableOn('#d9534f')).toBe('#000000');
    expect(readableOn('#e0a84e')).toBe('#000000');
    expect(readableOn('#ff0')).toBe('#000000');
    expect(readableOn('#1c1c1e')).toBe('#ffffff');
    expect(readableOn(null)).toBe('#ffffff');
    expect(readableOn('red')).toBe('#ffffff');
  });

  it('keeps times short and steady', () => {
    expect(elapsed(12_400)).toBe('12s');
    expect(elapsed(192_000)).toBe('3m 12s');
    expect(elapsed(12 * 60_000 + 5_000)).toBe('12m');
    expect(elapsed(64 * 60_000)).toBe('1h 4m');
    expect(elapsed(-5)).toBe('0s');
  });
});

describe('title bar: the window counts', () => {
  it('counts what needs you, and leaves stopped tunnels out', () => {
    const tabs = [
      { key: 1, state: 'running' },
      { key: 2, state: 'disconnected' },
      { key: 3, state: 'failed' },
      { key: 4, state: 'closed' },
      { key: 5, state: 'running', notice: { kind: 'done' } },
    ];
    const tunnels = [{ state: 'running' as const }, { state: 'reconnecting' as const }, { state: 'stopped' as const }, { state: 'failed' as const }];
    const c = counts(tabs, tunnels);
    expect(c.down.map((t) => t.key)).toEqual([2, 3]);
    expect(c.notices.map((t) => t.key)).toEqual([5]);
    expect(c.tunnels.wanted).toBe(3);
    expect(c.tunnels.up).toBe(1);
    expect(c.tunnels.problems).toHaveLength(2);
  });
});

/** Follows a bar through a list of widths, as a resize does. */
function follow(pick: (width: number, current: number) => number, widths: number[], start: number): number[] {
  let step = start;
  return widths.map((x) => (step = pick(x, step)));
}
const down = (from: number, to: number) => Array.from({ length: from - to + 1 }, (_, i) => from - i);

describe('title bar: the chips', () => {
  it('one for each kind that needs you, with names', () => {
    const tab = (key: number, state: string, notice?: object) => ({ key, title: `t${key}`, state, notice });
    const all = counts(
      [tab(1, 'running'), tab(2, 'disconnected'), tab(3, 'failed'), tab(4, 'running', {})],
      [{ name: 'db', state: 'running' as const }, { name: 'web', state: 'failed' as const }],
    );
    expect(sessionChips(all).map((c) => [c.kind, c.tone, c.full, c.title])).toEqual([
      ['down', 'amber', '2 disconnected', 'Disconnected: t2, t3'],
      ['notices', 'accent', '1 notice', 'Not seen yet: t4'],
      ['tunnels', 'amber', 'tunnels 1/2', 'Tunnels: 1 of 2 up. web failed'],
    ]);
    expect(sessionChips(counts([tab(1, 'running')], []))).toEqual([]);
  });
});

describe('status bar: trimming when it is narrow', () => {
  const w: StatusWidths = {
    state: 70,
    path: { full: 150, middle: 90, last: 50 },
    cmd: { full: 160, time: 60 },
    route: 190,
    log: 60,
    size: 45,
    gap: 16,
  };

  it('adds up the pieces of a step, with the gaps', () => {
    expect(statusNeed(STATUS_LADDER[0], w)).toBe(70 + 150 + 160 + 190 + 60 + 45 + 5 * 16);
    // No command and no route: no gaps for them.
    expect(statusNeed(STATUS_LADDER[0], { ...w, cmd: { full: 0, time: 0 }, route: 0 })).toBe(70 + 150 + 60 + 45 + 3 * 16);
  });

  it('gives up the route, the middle, the words, the folder to its name, the command', () => {
    const steps = follow((x, c) => pickStatus(w, x, c), down(900, 200), 0);
    expect(steps.filter((s, i) => s !== steps[i - 1])).toEqual([0, 1, 2, 3, 4, 5]);
    expect(STATUS_LADDER[5]).toEqual({ path: 'last', cmd: 'none', route: false });
  });

  it('goes back only with room to spare, and settles at once', () => {
    const exact = statusNeed(STATUS_LADDER[1], w);
    expect(pickStatus(w, exact, 0)).toBe(1);
    expect(pickStatus(w, exact, 4)).toBe(2);
    expect(pickStatus(w, exact + SLACK, 4)).toBe(1);
    for (const x of down(900, 200)) {
      STATUS_LADDER.forEach((_, from) => {
        const once = pickStatus(w, x, from);
        expect(pickStatus(w, x, once)).toBe(once);
      });
    }
  });

  it('a clock that grows a digit does not flicker', () => {
    const exact = statusNeed(STATUS_LADDER[0], w);
    const longer = { ...w, cmd: { full: 166, time: 66 } };
    const first = pickStatus(longer, exact, 0);
    expect(first).toBe(1);
    expect(pickStatus(w, exact, first)).toBe(1);
  });

  it('names the host only where it says why the session ended', () => {
    expect(stateText('ssh web1', 'connected', null)).toBe('connected');
    expect(stateText('ssh web1', 'disconnected', 'Disconnected (exit 255)')).toBe('ssh web1: Disconnected (exit 255)');
  });
});
