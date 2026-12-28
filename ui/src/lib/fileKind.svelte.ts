/**
 * A file's kind (note / log / config / secret / database) and the icon and colour that show it —
 * one source for the sidebar and the tabs, so a file has the same icon in both
 * (on a tab in the colour of documents: app.css, --tab-document).
 */
import { Database, File, FileText, KeyRound, ScrollText, Settings2, type Icon } from './icons';
import type { FileEntry } from './tauri';

export type FileKind = 'note' | 'log' | 'config' | 'secret' | 'database' | 'unknown';

const ICONS: Record<FileKind, Icon> = {
  note: FileText,
  log: ScrollText,
  config: Settings2,
  secret: KeyRound,
  database: Database,
  unknown: File,
};

export function kindIcon(kind: string | undefined): Icon {
  return ICONS[(kind ?? 'unknown') as FileKind] ?? File;
}

/** The colour class (`.kind-*` in app.css). */
export function kindClass(kind: string | undefined): string {
  switch (kind) {
    case 'note':   return 'kind-note';
    case 'log':    return 'kind-log';
    case 'config': return 'kind-config';
    case 'secret': return 'kind-secret';
    case 'database': return 'kind-database';
    default:       return 'kind-unknown';
  }
}

/** The indexer's rule (`file_utils::classify` in Rust), for files it hasn't seen. */
export function classifyPath(path: string): FileKind {
  const base = path.split('/').pop() ?? path;
  const dot = base.lastIndexOf('.');
  const ext = dot > 0 ? base.slice(dot + 1).toLowerCase() : '';
  if (isSecretName(base)) return 'secret';
  const env = base === '.env' || base.startsWith('.env.');
  if (base.startsWith('.') && (dot === 0 || env)) return 'config';
  if (DATABASE_EXTENSIONS.includes(ext)) return 'database';
  if (isLogName(base)) return 'log';
  if (['conf', 'ini', 'json', 'jsonl', 'ndjson', 'yaml', 'yml'].includes(ext)) return 'config';
  return 'note';
}

/** `log_filter::is_log` in Rust, as Find takes them: `.log`, rotated `.log.1`, `.out`. */
const isLogName = (name: string) => /\.(log|out)$|\.log\./i.test(name);

/** SQLite files, by name (`database_file::EXTENSIONS` in Rust): what one really is shows when it opens. */
const DATABASE_EXTENSIONS = ['db', 'sqlite', 'sqlite3', 'db3'];
const ENV_TEMPLATES = ['.env.example', '.env.sample', '.env.template', '.env.dist'];
const ENV_TEMPLATE_STEMS = ['example', 'sample', 'template', 'dist'];
const SECRET_NAMES = ['.netrc', '.pgpass', '.git-credentials', '.npmrc', '.pypirc', 'id_rsa', 'id_dsa', 'id_ecdsa', 'id_ed25519'];
const SECRET_EXTENSIONS = ['pem', 'key', 'p12', 'pfx', 'jks', 'keystore'];

/** Files that typically hold credentials (`file_utils::is_secret_name` in Rust). */
export function isSecretName(name: string): boolean {
  if (name === '.env' || name.startsWith('.env.')) return !ENV_TEMPLATES.includes(name);
  if (SECRET_NAMES.includes(name)) return true;
  const dot = name.lastIndexOf('.');
  if (dot > 0 && name.slice(dot + 1).toLowerCase() === 'env') return !ENV_TEMPLATE_STEMS.includes(name.slice(0, dot).toLowerCase());
  return dot > 0 && SECRET_EXTENSIONS.includes(name.slice(dot + 1).toLowerCase());
}

/**
 * Kinds of the indexed files, as the sidebar knows them. App keeps it in step
 * with its file list; anything not in the index falls back to `classifyPath`.
 */
class FileKinds {
  private byPath = $state.raw(new Map<string, string>());

  update(files: FileEntry[]): void {
    this.byPath = new Map(files.map((f) => [f.path, f.file_kind]));
  }

  of(path: string): string {
    return this.byPath.get(path) ?? classifyPath(path);
  }
}

export const fileKinds = new FileKinds();
