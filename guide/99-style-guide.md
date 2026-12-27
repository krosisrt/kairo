---
title: "Style guide"
description: "How this guide is written, and what keeps it true"
order: 99
reviewed: 1.9.0 80711460
---

<!-- topic: guide.style -->
# Style guide

For whoever writes or checks a page. It applies the general rules for help and guides to Kairo, and it is not shown in the app.

---

## The rule above the others

**The code is the only source.** No sentence without the code behind it: no label, key, limit or behaviour that was not read
there. When in doubt, leave it out.

- While you write a page, keep a ledger: one line for each claim, with the file and line that prove it. A claim without
  proof is cut.
- A fault you find in the app goes on the list of faults. It is not fixed on the side. The page says what the app does today.
- A change to what people see changes the page in the same commit.

---

## The pages

| Part | Files | Holds |
| --- | --- | --- |
| Index | `00-INDEX.md` | Kairo in a paragraph, the pages, two reading orders |
| Chapters | `01-…` to `19-…` | How things work, in the order a new user reads them |
| What's new | `20-whats-new.md` | The only page with history |
| Appendices | `appendices/` | Lists to look things up in |
| Style guide | `99-style-guide.md` | This page |

- **A chapter explains, an appendix lists.** A long table in a chapter moves to an appendix, with a link.
- **Length:** about 250 lines for a chapter. An appendix has no limit.
- **Headings:** one of level 1, then level 2 for each subject with `---` between them, level 3 only where needed. Nothing below.
- **A chapter ends** with `## What’s next`: two to four links.
- **The index** lists only pages that exist.

### The lines at the top

```yaml
---
title: "The window"             # the first heading, word for word
description: "What the page is for, in one sentence"
order: 3                        # the number of the file; an appendix has 100 more
reviewed: 1.9.0 80711460        # the release and commit it was last read against
---
```

Change `reviewed` only after you have read the whole page against the code. The app shows its version at the foot of the page.

---

## Topics

```markdown
<!-- topic: window.tabs -->
## Tabs
```

- The comment is on the line right above the heading. The section ends at the next heading of the same level or a higher one.
- The app opens topics. It never names a file or a heading, so both can change.
- **An id never changes** once it is published. When a section moves, its comment moves with it.
- An id starts with its subject: `window.`, `search.`, `hosts.`, `terminals.`, `databases.`, `reference.`.
- A section for one system only says so: `<!-- topic: window.linux os=linux -->`.

---

## Words

- **Plain words, short sentences.** One thing at a time. No word that a user would have to look up, unless the app shows it.
- **Say "you".** Say what to do first, then what happens.
- **Describe Kairo as it is.** No "used to", no "since 1.9". History is in What's new.
- **Bold is a label of the app, letter for letter,** or the words that open an item of a list. The way to a place is
  **Settings** › **Shortcuts**.
- **Code font** is for what you type, file names and values.
- No praise ("powerful", "easy"), no emoji, no exclamation marks.
- **Notes:** `NOTE`, `TIP` and `WARNING` in GitHub's form, one for a subject at most. `WARNING` only where something can be lost
  or become known.
- **Tables** for lists with three columns or more. Never in place of a sentence.
- **Links** go to pages of the guide only, with the whole file name: `[03-the-window.md](03-the-window.md#window.tabs)`.

---

## Keys

```markdown
<kbd data-key="split">⌘\\</kbd>
```

- `data-key` is the name in `shortcuts.json`. The text is the first key it has on a Mac. In the app, readers see their own key.
- **Write a backslash twice.** Markdown takes a single one as the start of an escape, and the tag no longer closes.
- In a page about terminals add `data-in="terminal"`. On Linux many keys are different there.
- Keys that nobody can change have no `data-key`: <kbd>Esc</kbd>, or a key held during a click.

## Buttons

```markdown
<i data-icon="panel-left"></i> **Toggle sidebar**
```

- The icon is Lucide's name for the drawing that the button has in Kairo.
- An icon never stands alone. The label follows it, because a page on the web shows only the label.
- The label is the button's tooltip, without the key.
- A button that is only a **+** is written as **+**, without the icon: both together read as two of them.
- There are no pictures.

## Examples

The guide is public. Every name in it is invented.

- Hosts: `web1`, `db1`, `gateway`, or a name under `example.com`.
- Addresses: `192.0.2.…`, `198.51.100.…` or `203.0.113.…`, which are kept for documents.
- People: `anna`, `ben`. Folders: `~/notes`, `~/logs`.

---

## Parts made from the code

The lists of keys and commands are written by `node ui/scripts/guide.mjs`, between `<!-- generated:start … -->` and
`<!-- generated:end … -->`. Never edit them by hand.

## What is checked at every push

- Topics: their form, each one only once, a heading under each.
- Links: the page and the topic exist.
- Keys: the name exists, and the text is the Mac's key.
- Icons: Kairo's interface has them, and a label follows.
- Names: no address or host that is not an example.
- The lines at the top, the headings, the end of a chapter, the language of a code block.
- Generated parts: they are as the code has them.
