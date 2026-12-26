-- What Skein 1.2.0 adds to ../1.1/skein.sql: databases.
CREATE TABLE IF NOT EXISTS query (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  connection_id TEXT NOT NULL REFERENCES connection(id) ON DELETE CASCADE,
  sql TEXT NOT NULL,
  ran_at TEXT NOT NULL,
  elapsed_ms INTEGER NOT NULL,
  outcome TEXT NOT NULL,
  row_count INTEGER NOT NULL,
  more INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS query_connection ON query(connection_id, id);
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF09MADEXVPSKEJNHXSTAA09', 'orders', 'postgres', 'Front', 'Orders', NULL, NULL, '{"host":"192.0.2.50","port":5432,"database":"shop","user":"reader","tls":"prefer","via":"nas","history":true}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO connection (id, name, kind, folder, title, icon, notes, params, created_at, updated_at) VALUES ('01JF10MADEXVPSKEJNHXSTAA10', 'books', 'sqlite', NULL, NULL, NULL, NULL, '{"file":"~/books.db","history":true}', '2026-11-02T08:00:00Z', '2026-11-02T08:00:00Z');
INSERT INTO credential (connection_id, role, keychain_name) VALUES ('01JF09MADEXVPSKEJNHXSTAA09', 'password', 'orders-db');
INSERT INTO query (connection_id, sql, ran_at, elapsed_ms, outcome, row_count, more) VALUES ('01JF09MADEXVPSKEJNHXSTAA09', 'select 1', '2026-12-20T10:00:00Z', 4, 'done', 1, 0);
