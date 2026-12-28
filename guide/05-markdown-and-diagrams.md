---
title: "Markdown and diagrams"
description: "The preview of a note, what it can show, diagrams, slides, and an HTML file to give away"
order: 5
reviewed: 1.12.0 9a6983e2
---

<!-- topic: markdown.overview -->
# Markdown and diagrams

A Markdown note is plain text with a few signs in it: `#` for a heading, `*` for a list. You write the text in one tab, and Kairo shows the
finished page in another, the preview. Mermaid and PlantUML diagrams are drawn there too, on your computer.

---

<!-- topic: markdown.preview -->
## Open the preview

1. Open a `.md` file.
2. Click <i data-icon="eye"></i> **Open preview in another pane** in the toolbar of the document.

The preview opens in the pane beside your text. If there is no pane there, Kairo makes one on the right. It follows what you type, also
before you save. The keyboard stays with your text.

The menu of the tab has two more ways:

- **Open Preview** shows the preview in the same pane. The button does this too when the window has no room for
  one more pane.
- **Open Preview to the Side** does what the button does.

A file in the sidebar has **Open Preview** in its menu too.

You cannot write in the preview. Its toolbar has:

- <i data-icon="download"></i> **Export rendered HTML…** makes a file for others:
  [Give a note to someone](05-markdown-and-diagrams.md#markdown.export).
- <i data-icon="stretch-horizontal"></i> **Use full width** lets the text take the whole pane, not only a width that is easy to read. It is
  off again when the pane shows another document.
- <i data-icon="list-tree"></i> **Show outline** and **Hide outline**: the list of the headings. Click one to go there.
- <i data-icon="search"></i> **Find in file** looks in the text as the preview shows it. To replace, use the tab with the text.

<kbd data-key="zoomIn">⌘+</kbd> and <kbd data-key="zoomOut">⌘-</kbd> make the text larger and smaller, and
<kbd data-key="zoomReset">⌘0</kbd> puts it back. This does not change your settings. The usual size and the fonts are in **Settings** ›
**Appearance** › **Fonts**. The wheel does the same while you hold <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>.

<!-- topic: markdown.links -->
### Links

- A web address opens in your browser.
- A link to a file, such as `[Plan](plan.md)`, opens it in Kairo. `[Costs](plan.md#costs)` goes to a heading of it.
- `[[plan]]` is a short link to another note. You can leave out `.md`. `[[plan#costs]]` goes to a heading, and `[[plan|the plan]]` shows
  other words. Kairo looks beside the note, then in the folders above it, then in all your indexed folders. If it finds more than one, you
  choose from a list.

When a `[[…]]` finds no file, or a heading is not there, a message says so. If the file of a `[[…]]` is outside your indexed folders, Kairo
asks before it opens it.

---

<!-- topic: markdown.forms -->
## What you can write

You do not have to remember the signs. Right-click in the text and choose **Add Markdown**: it puts in a heading, a list, a table, a link
and more. If you select text first, a form that can hold it goes around it.

These work beside the usual headings, lists, tables and links:

| You write | The preview shows |
| --- | --- |
| `- [ ] Call anna` | A box to tick. You tick it in the text: `- [x]` |
| `> [!NOTE]` on a line, the text under it with `>` | A coloured note. `TIP`, `IMPORTANT`, `WARNING` and `CAUTION` too |
| `Text[^1]`, and `[^1]: The note` on a line of its own | A footnote at the end of the page |
| `$a^2 + b^2$` | A formula in the line |
| `$$` around the formula, or a block with the language `math` | A formula on a line of its own |
| `Term`, and `: Meaning` on the next line | A list of terms |
| `<kbd>`, `<details>` and other HTML | A key, a part that opens |

A price such as `$20` stays text. A formula that Kairo does not understand is shown as you wrote it.

**Code** has colours when you name its language after the three signs that open the block, as in the example below. A very long block stays
plain. The languages are in [04-file-types.md](appendices/04-file-types.md#reference.file-types).

````markdown
```python
print("hello")
```
````

A block of shell commands also has a **▶** button that runs them in a terminal, after it asks you:
[13-running-commands.md](13-running-commands.md#commands.notes).

<!-- topic: markdown.limits -->
### What the preview leaves out

- **Pictures from the web** are not loaded. Pictures in your indexed folders are, up to 32 MB each.
- **The block between two `---` lines at the top** of a note, with its title and tags, is not shown.
- **Scripts, forms and `<style>` blocks** in the HTML of a note are left out.
- **Names such as `:smile:`** stay text.

---

<!-- topic: markdown.diagrams -->
## Diagrams

A diagram is text too. Put it in a block with the language `mermaid` or `plantuml`, and the preview draws it:

````markdown
```mermaid
flowchart LR
  web1 --> db1
```
````

To start from an example, right-click in the text and choose **Add Mermaid Diagram** or **Add PlantUML Diagram**. There is one for each kind
of diagram.

A diagram can also be a file of its own: `.mmd` or `.mermaid`, `.puml`, `.plantuml` or `.iuml`. Its preview shows only the diagram.

If there is a mistake in the text, the preview shows what the engine says in the place of the diagram. For Mermaid in a note, **Diagram
error:** stands before it. PlantUML draws its message as a picture, with your text up to the line of the mistake.

<!-- topic: markdown.diagrams.large -->
### See it larger, take it with you

In a note, move the pointer over a diagram and click **⤢**. The large view zooms from 50 % to 400 %. <kbd>Esc</kbd> closes it.

Right-click a diagram to use it somewhere else:

- **Copy SVG** copies the drawing as SVG text.
- **Export SVG…** saves a drawing that stays sharp at any size.
- **Export PNG…** saves a picture, at twice its size.

A diagram file has the same in its toolbar, and <i data-icon="scan"></i> **Fit diagram to width**. A PlantUML file with `newpage` in it has
several pages: turn them with <kbd>←</kbd> and <kbd>→</kbd>. An export takes the page you see.

<!-- topic: markdown.diagrams.colours -->
### Light or dark

Diagrams follow the colours of your notes. The sun or moon in the toolbar changes one view: **Light**, **Dark**, or back to following the
notes. Kairo forgets that choice when you close the tab or quit. The choice for all diagrams, and the themes to draw them with, are in
**Settings** › **Appearance** › **Colours**. A diagram that names its own theme keeps it.

<!-- topic: markdown.diagrams.plantuml -->
### PlantUML libraries

PlantUML can include ready-made parts with `!include <…>`. Kairo has the C4 library only. For another one, the preview says that it is not
included in Kairo.

---

<!-- topic: markdown.slides -->
## Slides

A note becomes a set of slides, in the format of Marp, when it starts like this:

```markdown
---
marp: true
---

# First slide

---

# Second slide
```

A line with `---` starts a new slide. The preview shows the slides one under the other, and the outline lists them. In such a note
**Add Markdown** also has **New Slide**, **Speaker Notes** and **Slide Class**.

What is different from other notes:

- Diagrams on slides are drawn light, unless they name their own theme.
- Names such as `:smile:` become pictures.
- Speaker notes are shown under their slide. They are not in the HTML file that you export.
- Shell commands on slides have no **▶** button.

Kairo does not show slides on the full screen one by one, and does not make a PDF or a PowerPoint file.

---

<!-- topic: markdown.export -->
## Give a note to someone

1. Open the preview.
2. Click <i data-icon="download"></i> **Export rendered HTML…** and choose where to save.

You get one HTML file that any browser opens, without Kairo.

- **What is in it:** what the preview shows, also what you have not saved yet, with diagrams, formulas and colours in code. Slides are
  exported as slides.
- **How it looks:** plain, not in your colours and fonts. It is light or dark as the reader's system is.
- **Diagrams** keep the colours that you see in the preview. If you do not know who reads the file, set them to **Light** first:
  [Light or dark](05-markdown-and-diagrams.md#markdown.diagrams.colours).

> [!NOTE]
> Pictures are not inside the file. It looks for them where the note does, so save it beside the note, and send the pictures with it.

There is no export to PDF, and no printing. A browser can print the HTML file.

---

## What’s next

- [07-tables.md](07-tables.md#tables.overview): the preview of CSV, JSON and Excel files
- [13-running-commands.md](13-running-commands.md#commands.notes): run the commands of a note
- [17-make-it-yours.md](17-make-it-yours.md#settings.appearance): fonts, colours and themes for your notes
