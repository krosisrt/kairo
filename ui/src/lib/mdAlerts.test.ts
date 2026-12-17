import { describe, it, expect } from 'vitest';
import { Marked } from 'marked';
import { alerts, alertKind, ALERT_KINDS } from './mdAlerts';

const md = new Marked();
md.use(alerts);
const render = (s: string) => md.parse(s) as string;

describe('GitHub alerts in the preview (OCU-27)', () => {
  it('each of the five becomes a callout with its title, the marker gone', () => {
    for (const k of ALERT_KINDS) {
      const html = render(`> [!${k.toUpperCase()}]\n> Something to know.`);
      expect(html).toContain(`<div class="md-alert md-alert-${k}">`);
      expect(html).toContain('<p class="md-alert-title">');
      expect(html).toContain('Something to know.');
      expect(html).not.toContain('[!');
      expect(html).not.toContain('<blockquote>');
    }
  });

  it('keeps the rest of the quote: paragraphs, lists, code', () => {
    const html = render('> [!TIP]\n> First.\n>\n> - one\n> - two\n>\n> ```\n> code\n> ```');
    expect(html).toContain('<p>First.</p>');
    expect(html).toContain('<li>one</li>');
    expect(html).toContain('<code>code\n</code>');
  });

  it('the marker on its own leaves no empty paragraph', () => {
    const html = render('> [!NOTE]\n>\n> After a blank line.');
    expect(html).not.toMatch(/<p>\s*<\/p>/);
    expect(html).toContain('<p>After a blank line.</p>');
  });

  it('any other quote stays a quote', () => {
    expect(render('> Just a quote.')).toContain('<blockquote>');
    expect(render('> [!NOTE] text on the same line')).toContain('<blockquote>');
    expect(render('> [!DANGER]\n> Not a GitHub alert.')).toContain('<blockquote>');
  });

  it('knows the marker only on the first line, in any case', () => {
    expect(alertKind('[!Warning]\nx')).toBe('warning');
    expect(alertKind('text\n[!NOTE]')).toBeNull();
  });
});
