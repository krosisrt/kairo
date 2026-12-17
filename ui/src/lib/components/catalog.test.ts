import { describe, it, expect } from 'vitest';
import {
  MARKDOWN, MERMAID, PLANTUML, escapeSnippet, fenced, imageTemplate, linkDestination, plainText, relativePath, tableFrom,
} from './catalog';

const ALL = [...MARKDOWN, ...MERMAID, ...PLANTUML];

describe('the components on offer (OCU-27, docs/insert-components/ANALYSIS.md)', () => {
  it('ids are unique, and labels are the approved ones in order', () => {
    expect(new Set(ALL.map((c) => c.id)).size).toBe(ALL.length);
    expect(MARKDOWN.filter((c) => c.group === 1).map((c) => c.label)).toEqual(['Heading 1', 'Heading 2', 'Heading 3']);
    expect(MARKDOWN.filter((c) => c.group === 2).map((c) => c.label)).toEqual(['Bulleted List', 'Numbered List', 'Task List', 'Table']);
    expect(MARKDOWN.filter((c) => c.group === 4).map((c) => c.label)).toEqual(
      ['Quote', 'Collapsible Section', 'Note', 'Tip', 'Important', 'Warning', 'Caution'],
    );
    expect(MARKDOWN.filter((c) => c.decksOnly).map((c) => c.label)).toEqual(['New Slide', 'Speaker Notes', 'Slide Class']);
    expect(MERMAID.filter((c) => !c.more).slice(0, 5).map((c) => c.label)).toEqual(
      ['Flowchart', 'Sequence Diagram', 'Class Diagram', 'State Diagram', 'Entity Relationship'],
    );
    expect(PLANTUML.filter((c) => !c.more).map((c) => c.label)).toEqual([
      'Sequence Diagram', 'Class Diagram', 'Activity Diagram', 'Component Diagram', 'State Diagram', 'Use Case Diagram',
      'C4 Container', 'Deployment Diagram', 'Entity Relationship', 'Mind Map', 'Gantt Chart',
    ]);
  });

  it('every template is small, its fields well formed, its braces balanced once read', () => {
    for (const c of ALL) {
      const lines = c.template.split('\n').length;
      expect(lines, c.id).toBeLessThanOrEqual(12);
      // Every unescaped { opens a ${ or #{ field and is closed.
      const stripped = c.template.replace(/\\[{}\\]/g, '');
      for (const m of stripped.matchAll(/\{/g)) {
        expect(['$', '#'], `${c.id}: a bare { must be escaped`).toContain(stripped[m.index! - 1]);
      }
      expect((stripped.match(/\{/g) ?? []).length, c.id).toBe((stripped.match(/\}/g) ?? []).length);
    }
  });

  it('PlantUML templates are whole diagrams: @start… and the matching @end…', () => {
    for (const c of PLANTUML) {
      const t = plainText(c.template).trim().split('\n');
      const kind = t[0].match(/^@start(\w+)$/)?.[1];
      expect(kind, c.id).toBeTruthy();
      expect(t[t.length - 1], c.id).toBe(`@end${kind}`);
    }
  });
});

describe('a snippet read as text', () => {
  it('fields give their placeholder, escaped braces their brace', () => {
    expect(plainText('A[${1:Start}] --> B\\{${2:Decision?}\\}')).toBe('A[Start] --> B{Decision?}');
    expect(plainText('x ${} y ${1} z')).toBe('x  y  z');
    expect(plainText('@startuml\n!theme x\n@enduml')).toBe('@startuml\n!theme x\n@enduml');
  });

  it('a selection put in a template stays text, never a field', () => {
    const s = 'a {b} ${c} #{d} \\e';
    expect(plainText(escapeSnippet(s))).toBe(s);
  });
});

describe('built around a selection', () => {
  const get = (id: string) => [...MARKDOWN].find((c) => c.id === id)!;
  it('lists: one item per line, old markers gone', () => {
    expect(plainText(get('md-bullets').wrap!('one\n2. two\n\n- three'))).toBe('- one\n- two\n- three');
    expect(plainText(get('md-numbers').wrap!('a\nb'))).toBe('1. a\n2. b');
    expect(plainText(get('md-tasks').wrap!('- [x] done\nnext'))).toBe('- [ ] done\n- [ ] next');
  });

  it('a quote, a code block, a collapsible section, a link, an alert', () => {
    expect(plainText(get('md-quote').wrap!('a\n\nb'))).toBe('> a\n>\n> b');
    expect(plainText(get('md-code').wrap!('x = {1}'))).toBe('```language\nx = {1}\n```');
    expect(plainText(get('md-details').wrap!('body'))).toContain('<summary>Summary</summary>\n\nbody\n\n</details>');
    expect(plainText(get('md-link').wrap!('Kairo'))).toBe('[Kairo](https://)');
    expect(plainText(get('md-warning').wrap!('careful'))).toBe('> [!WARNING]\n> careful');
  });

  it('a table from CSV or tab-separated rows, the first row the header', () => {
    expect(tableFrom('name,size\na,1\nb,2')).toBe('| name | size |\n| --- | --- |\n| a | 1 |\n| b | 2 |');
    expect(tableFrom('x\ty')).toBe('| x | y |\n| --- | --- |');
    expect(tableFrom('no separators here')).toBeNull();
    expect(plainText(get('md-table').wrap!('a,b\n1,2'))).toBe('| a | b |\n| --- | --- |\n| 1 | 2 |');
  });
});

describe('Image… and diagrams in Markdown', () => {
  it('the picked image, relative to the document', () => {
    expect(relativePath('/n/docs', '/n/docs/img/a.png')).toBe('img/a.png');
    expect(relativePath('/n/docs/sub', '/n/pics/a.png')).toBe('../../pics/a.png');
    expect(plainText(imageTemplate('/n/docs', '/n/docs/a.png'))).toBe('![description](a.png)');
    expect(linkDestination('my pics/a (1).png')).toBe('<my pics/a (1).png>');
    expect(plainText(imageTemplate('/n', '/n/my {x}.png'))).toBe('![description](<my {x}.png>)');
  });

  it('a diagram in a Markdown document goes in a fence of its language', () => {
    expect(fenced('mermaid', 'pie')).toBe('```mermaid\npie\n```');
    expect(fenced('plantuml', '@startuml\n@enduml')).toBe('```plantuml\n@startuml\n@enduml\n```');
  });
});
