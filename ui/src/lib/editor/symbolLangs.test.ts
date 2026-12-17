import { describe, expect, it } from 'vitest';
import { hasSymbols } from './symbolLangs';

describe('hasSymbols', () => {
  it('knows code files by extension or name', () => {
    expect(hasSymbols('/a/b/x.PY')).toBe(true);
    expect(hasSymbols('/a/b/x.tsx')).toBe(true);
    expect(hasSymbols('/a/Rakefile')).toBe(true);
    expect(hasSymbols('/a/notes.md')).toBe(false);
    expect(hasSymbols('/a/.bashrc')).toBe(false);
  });

  it('reads a shebang when there is no extension', () => {
    expect(hasSymbols('/bin/tool', '#!/usr/bin/env python3\nprint(1)')).toBe(true);
    expect(hasSymbols('/bin/tool', '#!/bin/bash -e\n')).toBe(true);
    expect(hasSymbols('/bin/tool', '#!/usr/bin/env -S node --flag\n')).toBe(true);
    expect(hasSymbols('/bin/tool', '#!/usr/bin/python3.11\n')).toBe(true);
    expect(hasSymbols('/bin/tool', '#!/usr/bin/perl\n')).toBe(false);
    expect(hasSymbols('/bin/tool', 'plain text')).toBe(false);
  });
});
