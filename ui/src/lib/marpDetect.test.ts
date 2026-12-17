import { describe, expect, it } from 'vitest';
import { isMarpDocument } from './marpDetect';

describe('isMarpDocument', () => {
  it('recognises marp: true in the front matter', () => {
    expect(isMarpDocument('---\nmarp: true\ntheme: gaia\n---\n# Hello')).toBe(true);
    expect(isMarpDocument('---\r\ntitle: x\r\nmarp:   true  # deck\r\n---\r\n')).toBe(true);
    expect(isMarpDocument('﻿---\nmarp: true\n...\n')).toBe(true);
  });

  it('ignores plain markdown and marp outside the front matter', () => {
    expect(isMarpDocument('# Hello\n\nmarp: true')).toBe(false);
    expect(isMarpDocument('---\nmarp: false\n---\n')).toBe(false);
    expect(isMarpDocument('---\ntitle: x\n---\nmarp: true\n')).toBe(false);
    expect(isMarpDocument('text\n---\nmarp: true\n---\n')).toBe(false);
    expect(isMarpDocument('---\nmarp: true\n')).toBe(false); // never closed
  });
});
