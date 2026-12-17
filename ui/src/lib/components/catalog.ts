/**
 * Add Markdown, Add Mermaid Diagram, Add PlantUML Diagram (OCU-27): the components a document's
 * right-click menu offers, in the order the owner approved (docs/insert-components/ANALYSIS.md,
 * "Decided", 2026-12-13).
 *
 * A template is a CodeMirror snippet: `${1:text}` is a field (the same number in several places
 * is one field, edited together), Tab moves to the next; `\{` and `\}` are literal braces.
 * Every Mermaid template is parsed by the bundled Mermaid in a test (catalog.test.ts), so a
 * Mermaid update that breaks one fails the CI gate.
 */

export type ComponentKind = 'markdown' | 'mermaid' | 'plantuml';

export interface Component {
  id: string;
  label: string;
  /** Items are grouped; a separator goes between groups. */
  group: number;
  /** Under More ▸. */
  more?: boolean;
  /** Marked "(beta)": the engine may still change its syntax. */
  beta?: boolean;
  /** Only in a Marp deck. */
  decksOnly?: boolean;
  /** A block (its own lines, blank lines around it in Markdown), or inline at the cursor. */
  block: boolean;
  template: string;
  /** With a selection: the component built around it, where that means something. */
  wrap?: (selection: string) => string;
  /** Image…: a file is picked first (its path relative to the document is `${path}`). */
  picksImage?: boolean;
}

/**
 * A selection put into a template as text. CodeMirror's snippets read `${…}` and `#{…}` as fields
 * and unescape only `\{` and `\}`: escaping the braces is enough, and a backslash stays as it is.
 */
export function escapeSnippet(s: string): string {
  return s.replace(/[{}]/g, (c) => `\\${c}`);
}

/** A template as the text it inserts with its placeholders as written (for a test, or a copy). */
export function plainText(template: string): string {
  let out = '';
  for (let i = 0; i < template.length; i++) {
    const c = template[i];
    if (c === '\\' && (template[i + 1] === '{' || template[i + 1] === '}')) {
      out += template[++i];
    } else if ((c === '$' || c === '#') && template[i + 1] === '{') {
      const end = template.indexOf('}', i + 2);
      const inner = template.slice(i + 2, end);
      const colon = inner.indexOf(':');
      out += colon === -1 ? (/^\d*$/.test(inner) ? '' : inner) : inner.slice(colon + 1);
      i = end;
    } else {
      out += c;
    }
  }
  return out;
}

const lines = (s: string) => s.split(/\r?\n/).filter((l) => l.trim() !== '');

/** CSV or tab-separated rows as a Markdown table (the first row the header). */
export function tableFrom(selection: string): string | null {
  const rows = lines(selection);
  if (rows.length < 1) return null;
  const sep = rows[0].includes('\t') ? '\t' : rows[0].includes(',') ? ',' : null;
  if (!sep) return null;
  const cells = rows.map((r) => r.split(sep).map((c) => c.trim().replace(/\|/g, '\\|')));
  const width = Math.max(...cells.map((r) => r.length));
  const row = (r: string[]) => `| ${Array.from({ length: width }, (_, i) => escapeSnippet(r[i] ?? '')).join(' | ')} |`;
  return [row(cells[0]), `|${' --- |'.repeat(width)}`, ...cells.slice(1).map(row)].join('\n');
}

const each = (prefix: (i: number) => string) => (sel: string) =>
  lines(sel).map((l, i) => `${prefix(i)}${escapeSnippet(l.replace(/^\s*([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/, ''))}`).join('\n');

const quoted = (prefix: string) => (sel: string) =>
  sel.split(/\r?\n/).map((l) => (l ? `${prefix}${escapeSnippet(l)}` : prefix.trimEnd())).join('\n');

export const MARKDOWN: readonly Component[] = [
  { id: 'md-h1', label: 'Heading 1', group: 1, block: true, template: '# ${1:Heading}', wrap: (s) => `# ${escapeSnippet(s.trim())}` },
  { id: 'md-h2', label: 'Heading 2', group: 1, block: true, template: '## ${1:Heading}', wrap: (s) => `## ${escapeSnippet(s.trim())}` },
  { id: 'md-h3', label: 'Heading 3', group: 1, block: true, template: '### ${1:Heading}', wrap: (s) => `### ${escapeSnippet(s.trim())}` },

  { id: 'md-bullets', label: 'Bulleted List', group: 2, block: true, template: '- ${1:First}\n- ${2:Second}\n- ${3:Third}', wrap: each(() => '- ') },
  { id: 'md-numbers', label: 'Numbered List', group: 2, block: true, template: '1. ${1:First}\n2. ${2:Second}\n3. ${3:Third}', wrap: each((i) => `${i + 1}. `) },
  { id: 'md-tasks', label: 'Task List', group: 2, block: true, template: '- [ ] ${1:To do}\n- [ ] ${2:Next}\n- [x] ${3:Done}', wrap: each(() => '- [ ] ') },
  {
    id: 'md-table', label: 'Table', group: 2, block: true,
    template: '| ${1:Column} | ${2:Column} |\n| --- | --- |\n| ${3:Cell} | ${4:Cell} |',
    wrap: (s) => tableFrom(s) ?? `| ${escapeSnippet(s.trim())} | \${1:Column} |\n| --- | --- |\n| \${2:Cell} | \${3:Cell} |`,
  },

  { id: 'md-code', label: 'Code Block', group: 3, block: true, template: '```${1:language}\n${2:code}\n```', wrap: (s) => `\`\`\`\${1:language}\n${escapeSnippet(s)}\n\`\`\`` },
  { id: 'md-shell', label: 'Shell Commands', group: 3, block: true, template: '```bash\n${1:echo hello}\n```', wrap: (s) => `\`\`\`bash\n${escapeSnippet(s)}\n\`\`\`` },

  { id: 'md-quote', label: 'Quote', group: 4, block: true, template: '> ${1:Quoted text}', wrap: quoted('> ') },
  {
    id: 'md-details', label: 'Collapsible Section', group: 4, block: true,
    template: '<details>\n<summary>${1:Summary}</summary>\n\n${2:Hidden until opened.}\n\n</details>',
    wrap: (s) => `<details>\n<summary>\${1:Summary}</summary>\n\n${escapeSnippet(s)}\n\n</details>`,
  },
  { id: 'md-note', label: 'Note', group: 4, block: true, template: '> [!NOTE]\n> ${1:Useful information.}', wrap: (s) => `> [!NOTE]\n${quoted('> ')(s)}` },
  { id: 'md-tip', label: 'Tip', group: 4, block: true, template: '> [!TIP]\n> ${1:A helpful suggestion.}', wrap: (s) => `> [!TIP]\n${quoted('> ')(s)}` },
  { id: 'md-important', label: 'Important', group: 4, block: true, template: '> [!IMPORTANT]\n> ${1:Something to know.}', wrap: (s) => `> [!IMPORTANT]\n${quoted('> ')(s)}` },
  { id: 'md-warning', label: 'Warning', group: 4, block: true, template: '> [!WARNING]\n> ${1:Needs attention.}', wrap: (s) => `> [!WARNING]\n${quoted('> ')(s)}` },
  { id: 'md-caution', label: 'Caution', group: 4, block: true, template: '> [!CAUTION]\n> ${1:Risk of a bad outcome.}', wrap: (s) => `> [!CAUTION]\n${quoted('> ')(s)}` },

  { id: 'md-link', label: 'Link', group: 5, block: false, template: '[${1:text}](${2:https://})', wrap: (s) => `[${escapeSnippet(s)}](\${1:https://})` },
  { id: 'md-image', label: 'Image…', group: 5, block: false, picksImage: true, template: '![${1:description}](${path})' },
  { id: 'md-rule', label: 'Divider', group: 5, block: true, template: '---' },
  { id: 'md-comment', label: 'Comment', group: 5, block: true, template: '<!-- ${1:Not shown in the preview} -->', wrap: (s) => `<!-- ${escapeSnippet(s)} -->` },

  { id: 'md-slide', label: 'New Slide', group: 6, decksOnly: true, block: true, template: '---\n\n# ${1:Slide title}\n\n${2:Content}' },
  { id: 'md-notes', label: 'Speaker Notes', group: 6, decksOnly: true, block: true, template: '<!--\n${1:Notes for the speaker}\n-->' },
  { id: 'md-class', label: 'Slide Class', group: 6, decksOnly: true, block: true, template: '<!-- _class: ${1:lead} -->' },
];

const mmd = (id: string, label: string, group: number, body: string, opts: { more?: boolean; beta?: boolean } = {}): Component => ({
  id: `mmd-${id}`, label, group, block: true, template: body, ...opts,
});

/** Mermaid: the 13 most used in four groups, the rest under More (betas last, marked). */
export const MERMAID_MAIN: readonly Component[] = [
  mmd('flowchart', 'Flowchart', 1,
    'flowchart LR\n  A[${1:Start}] --> B\\{${2:Decision?}\\}\n  B -->|yes| C[${3:Do it}]\n  B -->|no| D[${4:Skip}]'),
  mmd('sequence', 'Sequence Diagram', 1,
    'sequenceDiagram\n  participant ${1:User}\n  participant ${2:App}\n  ${1:User}->>${2:App}: ${3:request}\n  ${2:App}-->>${1:User}: ${4:response}'),
  mmd('class', 'Class Diagram', 1,
    'classDiagram\n  class ${1:Order} \\{\n    +int id\n    +total() float\n  \\}\n  ${2:Customer} "1" --> "*" ${1:Order}'),
  mmd('state', 'State Diagram', 1,
    'stateDiagram-v2\n  [*] --> ${1:Idle}\n  ${1:Idle} --> ${2:Running}: start\n  ${2:Running} --> ${1:Idle}: stop\n  ${2:Running} --> [*]'),
  mmd('er', 'Entity Relationship', 1,
    'erDiagram\n  ${1:CUSTOMER} ||--o\\{ ${2:ORDER} : places\n  ${1:CUSTOMER} \\{\n    string name\n  \\}\n  ${2:ORDER} \\{\n    int id\n  \\}'),

  mmd('gantt', 'Gantt Chart', 2,
    'gantt\n  title ${1:Plan}\n  dateFormat YYYY-MM-DD\n  section ${2:Phase}\n  ${3:Design} :a1, 2026-01-05, 5d\n  ${4:Build} :after a1, 10d'),
  mmd('timeline', 'Timeline', 2, 'timeline\n  title ${1:History}\n  ${2:2025} : ${3:First release}\n  ${4:2026} : ${5:Second release}'),
  mmd('kanban', 'Kanban', 2,
    'kanban\n  todo[${1:To do}]\n    t1[${2:Write the spec}]\n  doing[${3:Doing}]\n    t2[${4:Build it}]\n  done[${5:Done}]'),
  mmd('git', 'Git Graph', 2,
    'gitGraph\n  commit\n  branch ${1:feature}\n  checkout ${1:feature}\n  commit\n  checkout main\n  merge ${1:feature}'),

  mmd('mindmap', 'Mindmap', 3, 'mindmap\n  root((${1:Topic}))\n    ${2:Idea}\n      ${3:Detail}\n    ${4:Another idea}'),
  mmd('journey', 'User Journey', 3,
    'journey\n  title ${1:A day at work}\n  section ${2:Morning}\n    ${3:Make coffee}: 5: Me\n    ${4:Read mail}: 3: Me'),

  mmd('pie', 'Pie Chart', 4, 'pie title ${1:Share}\n  "${2:A}" : 40\n  "${3:B}" : 35\n  "${4:C}" : 25'),
  mmd('xy', 'XY Chart', 4,
    'xychart\n  title "${1:Monthly sales}"\n  x-axis [Jan, Feb, Mar, Apr]\n  y-axis "${2:Orders}" 0 --> 50\n  bar [12, 25, 31, 44]\n  line [12, 25, 31, 44]'),
  mmd('quadrant', 'Quadrant Chart', 4,
    'quadrantChart\n  title ${1:Priorities}\n  x-axis Low effort --> High effort\n  y-axis Low value --> High value\n  quadrant-1 Plan\n  quadrant-2 Do now\n  quadrant-3 Skip\n  quadrant-4 Delegate\n  ${2:Idea A}: [0.3, 0.8]'),
];

/**
 * Under More, from this Mermaid's grammars (2026-12-13, Mermaid 11.17.2): each parsed in the test.
 * The betas last, marked: their keywords and syntax can change between Mermaid releases.
 */
export const MERMAID_MORE: Component[] = [
  mmd('architecture', 'Architecture', 5,
    'architecture-beta\n  group api(cloud)[${1:API}]\n  service db(database)[${2:Database}] in api\n  service server(server)[${3:Server}] in api\n  service web(internet)[Internet]\n  web:R -- L:server\n  server:R -- L:db', { more: true }),
  mmd('block', 'Block', 5,
    'block\n  columns 3\n  web["${1:Web app}"] api["${2:API}"] db[("${3:Database}")]\n  web --> api\n  api --> db', { more: true }),
  mmd('c4', 'C4 Context', 5,
    'C4Context\n  title ${1:Online shop}\n  Person(customer, "${2:Customer}", "Buys products online")\n  System(shop, "${3:Web shop}", "Takes and tracks orders")\n  System_Ext(payments, "Payment provider")\n  Rel(customer, shop, "Places orders")\n  Rel(shop, payments, "Charges cards")', { more: true }),
  mmd('packet', 'Packet', 5,
    'packet\ntitle ${1:UDP header}\n+16: "Source port"\n+16: "Destination port"\n+16: "Length"\n+16: "Checksum"\n+32: "Data"', { more: true }),
  mmd('radar', 'Radar', 5,
    'radar-beta\n  title ${1:Team skills}\n  axis design["Design"], code["Code"], ops["Ops"], data["Data"]\n  curve alice["Alice"]\\{4, 3, 2, 5\\}\n  curve bob["Bob"]\\{2, 5, 4, 3\\}\n  max 5', { more: true }),
  mmd('requirement', 'Requirement', 5,
    'requirementDiagram\n  requirement sign_in \\{\n    text: ${1:Users can sign in}\n  \\}\n  element login_page \\{\n    type: web page\n  \\}\n  login_page - satisfies -> sign_in', { more: true }),
  mmd('sankey', 'Sankey', 5,
    'sankey\nSalary,Budget,3000\nBudget,Rent,1200\nBudget,Food,600\nBudget,Savings,700\nBudget,Other,500', { more: true }),
  mmd('treemap', 'Treemap', 5,
    'treemap-beta\n"${1:Revenue}"\n  "Product A": 40\n  "Product B": 25\n"${2:Costs}"\n  "Staff": 30\n  "Hosting": 10', { more: true }),

  mmd('venn', 'Venn', 6,
    'venn-beta\n  title ${1:Product sweet spot}\n  set Desirable\n  set Feasible\n  set Viable\n  union Desirable,Feasible,Viable["Innovation"]', { more: true, beta: true }),
  mmd('ishikawa', 'Ishikawa (fishbone)', 6,
    'ishikawa-beta\n  ${1:Late delivery}\n  People\n    Understaffed\n  Process\n    No checklist\n  Tools\n    Old scanner', { more: true, beta: true }),
  mmd('wardley', 'Wardley Map', 6,
    'wardley-beta\ntitle ${1:Tea shop}\nanchor Customer [0.95, 0.63]\ncomponent Cup of Tea [0.79, 0.61]\ncomponent Kettle [0.43, 0.35]\nCustomer -> Cup of Tea\nCup of Tea -> Kettle\nevolve Kettle 0.62', { more: true, beta: true }),
  mmd('cynefin', 'Cynefin', 6,
    'cynefin-beta\n  complex\n    "${1:Run safe-to-fail probes}"\n  complicated\n    "Ask the experts"\n  clear\n    "Follow the runbook"\n  complex --> complicated : "Pattern found"', { more: true, beta: true }),
  mmd('railroad', 'Railroad', 6,
    'railroad-beta\ntitle ${1:Signed number}\nnumber = sequence(\n    optional(choice(terminal("+"), terminal("-"))),\n    oneOrMore(nonterminal("digit"))\n) ;\ndigit = special("0 to 9") ;', { more: true, beta: true }),
  mmd('eventmodeling', 'Event Modeling', 6,
    'eventmodeling\ntf 01 ui CartScreen\ntf 02 cmd AddItem\ntf 03 evt ItemAdded\ntf 04 rmo CartItems\ntf 05 ui CartScreen', { more: true, beta: true }),
  mmd('swimlanes', 'Swimlanes', 6,
    'swimlane-beta LR\n  subgraph ${1:Customer}\n    order[Place order]\n  end\n  subgraph ${2:Shop}\n    pack[Pack items] --> ship[Ship order]\n  end\n  order --> pack', { more: true, beta: true }),
  mmd('treeview', 'Tree View', 6,
    'treeView-beta\n  ${1:my-project}/\n    src/\n      main.ts ## entry point\n    package.json\n    README.md', { more: true, beta: true }),
];

export const MERMAID: readonly Component[] = [...MERMAID_MAIN, ...MERMAID_MORE];

const puml = (id: string, label: string, group: number, body: string, more = false): Component => ({
  id: `puml-${id}`, label, group, more, block: true, template: body,
});

/**
 * PlantUML: each a whole diagram with its @start…/@end… lines, each seen rendered by the bundled
 * engine (Mac look, 2026-12-13), and rendered light and dark by the CI gate (OCU-42,
 * scripts/render-plantuml.mjs). Network is written with @startnwdiag (OCU-41): nwdiag inside
 * @startuml is "Unsupported diagram type" in the JS engine. Not offered: Chronology (this engine
 * does not know @startchronology), ArchiMate (its fixed light fills lose their labels in the
 * engine's dark mode).
 */
export const PLANTUML: readonly Component[] = [
  puml('sequence', 'Sequence Diagram', 1,
    '@startuml\nactor ${1:User}\nparticipant ${2:App}\n${1:User} -> ${2:App} : ${3:request}\n${2:App} --> ${1:User} : ${4:response}\n@enduml'),
  puml('class', 'Class Diagram', 1,
    '@startuml\nclass ${1:Order} \\{\n  +id: int\n  +total(): float\n\\}\nclass ${2:Customer}\n${2:Customer} "1" -- "*" ${1:Order}\n@enduml'),
  puml('activity', 'Activity Diagram', 1,
    '@startuml\nstart\n:${1:Receive request};\nif (${2:Valid?}) then (yes)\n  :${3:Process};\nelse (no)\n  :${4:Reject};\nendif\nstop\n@enduml'),
  puml('component', 'Component Diagram', 1,
    '@startuml\ncomponent [${1:Web App}] as web\ncomponent [${2:API}] as api\ndatabase "${3:Database}" as db\nweb --> api : HTTP\napi --> db : SQL\n@enduml'),
  puml('state', 'State Diagram', 1,
    '@startuml\n[*] --> ${1:Idle}\n${1:Idle} --> ${2:Running} : start\n${2:Running} --> ${1:Idle} : stop\n${2:Running} --> [*]\n@enduml'),
  puml('usecase', 'Use Case Diagram', 1,
    '@startuml\nleft to right direction\nactor ${1:User}\nrectangle "${2:System}" \\{\n  usecase "${3:Sign in}" as UC1\n  usecase "${4:Search}" as UC2\n\\}\n${1:User} --> UC1\n${1:User} --> UC2\n@enduml'),

  puml('c4', 'C4 Container', 2,
    '@startuml\n!include <C4/C4_Container>\nPerson(user, "${1:User}")\nSystem_Boundary(sys, "${2:System}") \\{\n  Container(web, "${3:Web App}", "${4:Svelte}")\n  ContainerDb(db, "${5:Database}", "${6:SQLite}")\n\\}\nRel(user, web, "Uses")\nRel(web, db, "Reads and writes")\n@enduml'),
  puml('deployment', 'Deployment Diagram', 2,
    '@startuml\nnode "${1:Server}" as server \\{\n  artifact "${2:app}" as app\n\\}\ndatabase "${3:Database}" as db\ncloud "${4:Users}" as users\nusers --> app\napp --> db\n@enduml'),
  puml('er', 'Entity Relationship', 2,
    '@startuml\nentity ${1:Customer} \\{\n  *id : number\n  name : text\n\\}\nentity ${2:Order} \\{\n  *id : number\n  *customer_id : number\n\\}\n${1:Customer} ||--o\\{ ${2:Order}\n@enduml'),

  puml('mindmap', 'Mind Map', 3, '@startmindmap\n* ${1:Topic}\n** ${2:Idea}\n*** ${3:Detail}\n** ${4:Another idea}\n@endmindmap'),
  puml('gantt', 'Gantt Chart', 3,
    '@startgantt\nProject starts 2026-01-05\n[${1:Design}] requires 5 days\n[${2:Build}] requires 10 days\n[${2:Build}] starts at [${1:Design}]\'s end\n@endgantt'),

  puml('object', 'Object Diagram', 4, '@startuml\nobject ${1:order} \\{\n  id = 1\n  total = 42.50\n\\}\nobject ${2:customer}\n${2:customer} --> ${1:order}\n@enduml', true),
  puml('timing', 'Timing Diagram', 4, '@startuml\nrobust "${1:Server}" as S\nconcise "${2:Client}" as C\n@0\nS is Idle\nC is Waiting\n@100\nS is Busy\nC is Done\n@enduml', true),
  puml('wbs', 'Work Breakdown (WBS)', 4, '@startwbs\n* ${1:Project}\n** ${2:Phase 1}\n*** ${3:Task}\n** ${4:Phase 2}\n@endwbs', true),
  puml('json', 'JSON Data', 4, '@startjson\n\\{\n  "${1:name}": "${2:value}",\n  "items": [1, 2, 3]\n\\}\n@endjson', true),
  puml('yaml', 'YAML Data', 4, '@startyaml\n${1:name}: ${2:value}\nitems:\n  - one\n  - two\n@endyaml', true),
  puml('salt', 'Wireframe (Salt)', 4, '@startsalt\n\\{\n  Login    | "${1:user}"\n  Password | "****"\n  [Cancel] | [  OK  ]\n\\}\n@endsalt', true),
  // nwdiag in its own @startnwdiag block: inside @startuml this engine says "Unsupported diagram type" (OCU-41).
  puml('network', 'Network (nwdiag)', 4, '@startnwdiag\nnwdiag \\{\n  network ${1:dmz} \\{\n    ${2:router} [address = "203.0.113.1"];\n    ${3:web} [address = "203.0.113.10"];\n  \\}\n  network ${4:lan} \\{\n    ${2:router} [address = "10.0.0.1"];\n    ${5:db} [address = "10.0.0.20"];\n  \\}\n\\}\n@endnwdiag', true),
  puml('regex', 'Regex', 4, '@startregex\n${1:[A-Z][a-z]+[0-9]+}\n@endregex', true),
  puml('ebnf', 'EBNF', 4, '@startebnf\n${1:greeting} = "hello", \\{ "!" \\} ;\n@endebnf', true),
];

/** `target` relative to the folder `fromDir` (both absolute, `/` separators). */
export function relativePath(fromDir: string, target: string): string {
  const a = fromDir.split('/').filter(Boolean);
  const b = target.split('/').filter(Boolean);
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return [...a.slice(i).map(() => '..'), ...b.slice(i)].join('/') || '.';
}

/** A path as a Markdown link destination: in <…> when it has spaces or parentheses. */
export function linkDestination(p: string): string {
  return /[\s()]/.test(p) ? `<${p.replace(/[<>]/g, encodeURIComponent)}>` : p;
}

/** Image…'s template with the picked file, relative to the document's folder. */
export function imageTemplate(docDir: string, image: string): string {
  const img = MARKDOWN.find((c) => c.picksImage)!;
  return img.template.replace('${path}', escapeSnippet(linkDestination(relativePath(docDir, image))));
}

/** A diagram as a Markdown document holds it: in a fence of its language. */
export function fenced(kind: 'mermaid' | 'plantuml', template: string): string {
  return `\`\`\`${kind}\n${template}\n\`\`\``;
}
