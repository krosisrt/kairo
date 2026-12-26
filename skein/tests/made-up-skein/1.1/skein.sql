-- Skein 1.1.0's database: see ../README.md. The dates are made up too.
PRAGMA journal_mode = WAL;
CREATE TABLE connection (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL DEFAULT 'ssh',
  folder TEXT,
  position INTEGER NOT NULL DEFAULT 0,
  title TEXT, icon TEXT, icon_color TEXT, text_color TEXT, tags TEXT, notes TEXT,
  open_as TEXT NOT NULL DEFAULT 'terminal',
  params TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE ssh_link (
  connection_id TEXT PRIMARY KEY REFERENCES connection(id) ON DELETE CASCADE,
  owner TEXT NOT NULL,
  file TEXT,
  line INTEGER,
  state TEXT NOT NULL DEFAULT 'in_step',
  seen_at TEXT
);
CREATE TABLE history (
  id INTEGER PRIMARY KEY,
  connection_id TEXT REFERENCES connection(id) ON DELETE SET NULL,
  target TEXT NOT NULL,
  opened_at TEXT NOT NULL,
  closed_at TEXT,
  exit INTEGER
);
CREATE INDEX history_opened ON history(opened_at);
-- Secrets by their keychain name only (D8): a file host's password
-- (role 'password', SKEIN-41), and what else a kind needs.
CREATE TABLE credential (
  connection_id TEXT NOT NULL REFERENCES connection(id) ON DELETE CASCADE,
  role TEXT NOT NULL,
  keychain_name TEXT NOT NULL,
  PRIMARY KEY (connection_id, role)
);
PRAGMA user_version = 1;
CREATE TABLE IF NOT EXISTS applied_fix (name TEXT PRIMARY KEY);
INSERT INTO applied_fix (name) VALUES ('skein-file-folder');
CREATE TABLE IF NOT EXISTS moved (
  connection_id TEXT PRIMARY KEY REFERENCES connection(id) ON DELETE CASCADE,
  folder TEXT
);
CREATE TABLE IF NOT EXISTS heading_folder (heading TEXT PRIMARY KEY, folder TEXT);
CREATE TABLE IF NOT EXISTS own_folder (position INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE);

-- Two hosts of the ssh config, one of them moved; one Skein wrote into skein.conf; one whose block is gone.
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF01MADEXVPSKEJNHXSTAA01', 'web1', 'ssh', 'Rack', 'Web front', 'globe', 'Reboot after 22:00', '{"hostName":"192.0.2.11","user":"admin"}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO ssh_link (connection_id, owner, file, line, state, seen_at) VALUES ('01JF01MADEXVPSKEJNHXSTAA01', 'config', '/home/someone/.ssh/config', 5, 'in_step', '2026-12-01T09:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF02MADEXVPSKEJNHXSTAA02', 'db-1', 'ssh', 'Rack', NULL, NULL, NULL, '{"hostName":"192.0.2.12"}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO ssh_link (connection_id, owner, file, line, state, seen_at) VALUES ('01JF02MADEXVPSKEJNHXSTAA02', 'config', '/home/someone/.ssh/config', 9, 'in_step', '2026-12-01T09:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF03MADEXVPSKEJNHXSTAA03', 'nas', 'ssh', 'Lab', NULL, NULL, NULL, '{"hostName":"192.0.2.20","user":"root","port":2222}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO ssh_link (connection_id, owner, file, line, state, seen_at) VALUES ('01JF03MADEXVPSKEJNHXSTAA03', 'written', '/home/someone/.ssh/config.d/skein.conf', 2, 'in_step', '2026-12-01T09:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF05MADEXVPSKEJNHXSTAA05', 'old-box', 'ssh', 'Rack', NULL, NULL, NULL, '{"hostName":"192.0.2.13"}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO ssh_link (connection_id, owner, file, line, state, seen_at) VALUES ('01JF05MADEXVPSKEJNHXSTAA05', 'config', '/home/someone/.ssh/config', 20, 'missing', '2026-12-01T09:00:00Z');
-- Skein's own.
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF04MADEXVPSKEJNHXSTAA04', 'pi', 'ssh', 'Lab', 'Raspberry', 'cpu', 'The one behind the television', '{"hostName":"192.0.2.30","user":"pi","proxyJump":"nas"}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO ssh_link (connection_id, owner, file, line, state, seen_at) VALUES ('01JF04MADEXVPSKEJNHXSTAA04', 'skein', NULL, NULL, 'in_step', NULL);
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF06MADEXVPSKEJNHXSTAA06', 'here', 'local', NULL, 'A shell here', NULL, NULL, '{"shell":"/bin/sh","args":["-l"]}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF08MADEXVPSKEJNHXSTAA08', 'train', 'mosh', 'Lab', NULL, NULL, NULL, '{"hostName":"192.0.2.31","user":"me"}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF07MADEXVPSKEJNHXSTAA07', 'backup-ftp', 'ftp', 'Lab', NULL, NULL, NULL, '{"host":"192.0.2.40","port":21,"user":"backup","tls":"explicit","passive":true}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO credential (connection_id, role, keychain_name) VALUES ('01JF07MADEXVPSKEJNHXSTAA07', 'password', 'ftp-backup');
INSERT INTO credential (connection_id, role, keychain_name) VALUES ('01JF07MADEXVPSKEJNHXSTAA07', 'cert_pin', 'ab12cd34');
INSERT INTO moved (connection_id, folder) VALUES ('01JF01MADEXVPSKEJNHXSTAA01', 'Front');
INSERT INTO heading_folder (heading, folder) VALUES ('Old', 'Attic');
INSERT INTO own_folder (name) VALUES ('Lab'), ('Empty for now');
INSERT INTO history (connection_id, target, opened_at) VALUES ('01JF01MADEXVPSKEJNHXSTAA01', 'web1', '2026-12-01T09:00:00Z');
