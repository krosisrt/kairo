import type { FileEntry, SearchResult } from './tauri';

export interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  children: TreeNode[];
  file?: FileEntry;
  matches?: SearchResult[];
  /** Hidden (its name or a folder above it starts with a dot): drawn dimmed. */
  hidden?: boolean;
}
