import { describe, it, expect } from 'vitest';
import { classifyPath, isSecretName, kindClass } from './fileKind.svelte';

describe('file kinds of hidden files', () => {
  it('.env files and private keys are secrets; templates and public keys are not', () => {
    for (const name of ['.env', '.env.local', '.env.production', 'server.pem', 'tls.KEY', 'id_ed25519', '.netrc']) {
      expect(isSecretName(name), name).toBe(true);
      expect(classifyPath(`/r/${name}`)).toBe('secret');
    }
    for (const name of ['.env.example', '.env.sample', 'id_ed25519.pub', 'keys.md', '.envrc']) {
      expect(isSecretName(name), name).toBe(false);
    }
  });

  it('dotfiles without an extension are config, as in the indexer', () => {
    expect(classifyPath('/r/.gitignore')).toBe('config');
    expect(classifyPath('/r/.env.example')).toBe('config');
    expect(classifyPath('/r/.eslintrc.json')).toBe('config');
    expect(classifyPath('/r/events.jsonl')).toBe('config');
    expect(classifyPath('/r/notes.md')).toBe('note');
  });

  it('SQLite files are databases', () => {
    for (const name of ['a.db', 'a.SQLite', 'a.sqlite3', 'a.db3']) expect(classifyPath(`/r/${name}`), name).toBe('database');
    expect(classifyPath('/r/a.db-wal')).toBe('note');
    expect(kindClass('database')).toBe('kind-database');
  });

  it('secrets have a colour of their own', () => {
    expect(kindClass('secret')).toBe('kind-secret');
  });
});
