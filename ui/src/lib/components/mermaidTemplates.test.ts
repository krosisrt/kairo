// @vitest-environment jsdom
// Every Mermaid template is parsed by the Mermaid Kairo bundles (OCU-27): an update that changes a
// diagram's syntax (the betas above all) fails here, in CI, not in a user's document.
// jsdom can parse but not lay out (no getBBox), so this parses; the Mac look renders.
import { describe, it, expect } from 'vitest';
import mermaid from 'mermaid';
import { MERMAID, plainText } from './catalog';

mermaid.initialize({ startOnLoad: false, securityLevel: 'strict' });

describe('Mermaid templates parse with the bundled Mermaid', () => {
  for (const c of MERMAID) {
    it(c.label, async () => {
      await expect(mermaid.parse(plainText(c.template))).resolves.toBeTruthy();
    });
  }
});
