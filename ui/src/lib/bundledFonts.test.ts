import { describe, expect, it } from 'vitest';
import { fontChoices, fontStack } from '@krosis/theme-kit';
import { BUNDLED_FONTS, bundledFont, useFont, withBundled } from './bundledFonts';

describe('the fonts shipped with Kairo', () => {
  it('are Cascadia Code and Cascadia Mono, each with an upright and an italic file', () => {
    expect(BUNDLED_FONTS.map((b) => b.family)).toEqual(['Cascadia Code', 'Cascadia Mono']);
    for (const b of BUNDLED_FONTS) {
      expect(b.files.upright).toMatch(/^cascadia\/Cascadia(Code|Mono)\.woff2$/);
      expect(b.files.italic).toMatch(/^cascadia\/Cascadia(Code|Mono)Italic\.woff2$/);
    }
  });

  it('are found by name, whatever the case', () => {
    expect(bundledFont('cascadia code')?.family).toBe('Cascadia Code');
    expect(bundledFont(' Cascadia Mono ')?.family).toBe('Cascadia Mono');
    expect(bundledFont('system')).toBeUndefined();
    expect(bundledFont(undefined)).toBeUndefined();
  });

  it('are always in the code font picker, once, also when installed', () => {
    const none = fontChoices('mono', withBundled([]), { platform: 'macos' }).map((c) => c.family);
    expect(none).toContain('Cascadia Code');
    expect(none).toContain('Cascadia Mono');
    const both = withBundled([{ family: 'cascadia code', monospace: true }, { family: 'Menlo', monospace: true }]);
    expect(both.filter((f) => f.family.toLowerCase() === 'cascadia code')).toHaveLength(1);
    expect(both.map((f) => f.family)).toContain('Cascadia Mono');
  });

  it('are drawn first when chosen; with no document there is nothing to load', async () => {
    expect(fontStack('Cascadia Mono', 'mono')).toMatch(/^'Cascadia Mono', /);
    await expect(useFont('Cascadia Code')).resolves.toBeUndefined();
    await expect(useFont('system')).resolves.toBeUndefined();
  });
});
