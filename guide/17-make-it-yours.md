---
title: "Make it yours"
description: "Colours, fonts and themes, your own shortcuts, and the files that Kairo lists"
order: 17
reviewed: 1.14.0 0fb6224f
---

<!-- topic: settings.overview -->
# Make it yours

<kbd data-key="settings">⌘,</kbd> opens the settings in a window of their own. This page is about what most people change first. Every
setting, with the value it has at first, is in [03-settings.md](appendices/03-settings.md#reference.settings).

---

<!-- topic: settings.window -->
## The settings window

Choose a page on the left: first the ones for the whole app, then those for documents, then those for hosts and databases. A change works
at once, in all your windows: there is no button to confirm it. A few pages for terminals have a **Save** button where you write something
longer, such as a macro.

| Page | What it is for |
| --- | --- |
| **General** | The size of the text, saving, new documents, the sidebar. On a Mac also the `kairo` command and updates |
| **Appearance** | Light or dark, colours, fonts and themes, for the window and your notes |
| **Shortcuts** | Every key, and [how to change it](17-make-it-yours.md#settings.shortcuts) |
| **Files** | Your folders, and which files Kairo lists |
| **Labels** | Names with a colour that you give to files: [03-the-window.md](03-the-window.md#window.labels) |
| **Highlighting** | Rules that colour text: [06-logs-and-highlighting.md](06-logs-and-highlighting.md#logs.rules) |
| **Tools** | The tools for text, and where a selection runs: [09-tools.md](09-tools.md#tools.overview) |
| **Connections** | Your ssh config and Kairo's own hosts: [11-ssh-hosts.md](11-ssh-hosts.md#hosts.ssh-config) |
| **Terminal** | Sessions, and the look of the terminals: [10-terminals.md](10-terminals.md#terminals.look) |
| **Library** | Macros, aliases and saved queries: [14-macros-and-aliases.md](14-macros-and-aliases.md#macros.overview) |
| **Secrets** | Passwords for macros: [14-macros-and-aliases.md](14-macros-and-aliases.md#macros.secrets) |
| **About** | The version, and links to this guide and to the keys |

<kbd>F1</kbd>, or <i data-icon="circle-question-mark"></i> **Help**, opens the guide about the page that you are on. <kbd>Esc</kbd> closes
the window, but not on the four pages from **Connections** to **Secrets**.

---

<!-- topic: settings.appearance -->
## Colours, fonts and themes

**Settings** › **Appearance** has five tabs. The quickest way to another look is the last one, **Themes**.

<!-- topic: settings.appearance.themes -->
### Choose a theme

A theme is a whole look: light or dark, the accent colour, the colours and the fonts of your notes.

1. Open **Themes**.
2. Choose one from the list.
3. Click **Apply**.

The themes that come with Kairo change the accent and the colours only. Your fonts stay as they are. The terminals have themes of their own,
in **Settings** › **Terminal** › **Themes**.

**Save current look…** keeps what you have now as a theme. Do this before you try others, and you can go back. **Export…** and **Import…**
take a theme to another computer. **Background**, **Code colours** and the themes of diagrams are not part of a theme.

<!-- topic: settings.appearance.interface -->
### Light, dark and the accent

In **Interface**:

- **Appearance** is **System**, **Light** or **Dark**. With **System**, Kairo changes when your computer does.
- **Text strength** makes the text of the window softer or stronger.
- **Accent** is the colour of the pane you are in, of buttons that are on, and of what is selected.

<!-- topic: settings.appearance.transparency os=mac -->
### See the desktop through the window

**Window opacity** says how much of your desktop shows through. **Notes opacity** does the same for your text. It follows the window until
you take away the tick at **Notes as opaque as the window**.

If **Appearance** is not the same as that of your Mac, for example **Dark** on a light Mac, the window is always opaque.

<!-- topic: settings.appearance.colours -->
### The colours of your notes

In **Colours**, a scheme is a set of colours for your text and its background. With **Follow the interface** you choose two: one for when
the window is dark, one for when it is light. With **One scheme** your notes always look the same.

- **Import…** takes schemes from iTerm2, Windows Terminal, Ghostty, base16 and Skein.
- **Adjust** changes one colour of the scheme: the background, the text, the cursor or the selection. If you then choose another scheme,
  these changes are gone. To keep them, use **Save as scheme…** first.
- **Minimum contrast** makes text that is too dim lighter or darker, until you can read it.
- **Diagrams** says how diagrams are drawn: [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md#markdown.diagrams.colours).

<!-- topic: settings.appearance.fonts -->
### Fonts

In **Fonts**, **Text font** is for the preview of a note, and **Code font** for the text you edit, for code and for comparing files. One
**Size** is for both. Cascadia Code and Cascadia Mono come with Kairo. The others in the list are the fonts of your computer.

---

<!-- topic: settings.shortcuts -->
## Your own shortcuts

**Settings** › **Shortcuts** lists every key.

1. Find the action. The field at the top takes a name or a key.
2. Click its key.
3. Press the new one. <kbd>Esc</kbd> leaves it as it is.

**×** removes a key. <i data-icon="undo-2"></i> **Back to default** brings back the one Kairo starts with, and **All back to default** does
it for all.

If another action has the key, Kairo names it. **Use it anyway** takes the key from the other. A macro or a saved query keeps its key: give
it another one yourself. Some keys cannot be taken, and Kairo says so.

Once you change an action it has one key, also if it came with two. Keys without a button belong to the system or to the editor, and cannot
be changed. The last part, **With the mouse, and in a search**, lists clicks with a key held and the keys of a search. They cannot be
changed either.

<!-- topic: settings.shortcuts.refused -->
### Keys that Kairo refuses

It says why each time:

- A key that types something, such as a letter alone. Use it with <kbd>⌘</kbd> or <kbd>⌃</kbd> on a Mac, with <kbd>Ctrl</kbd> or
  <kbd>Alt</kbd> on Linux. The keys <kbd>F1</kbd> to <kbd>F12</kbd> work alone.
- A key that the system keeps. On Linux you cannot choose a key with <kbd>Super</kbd>.
- A key that already does something while you edit a document.
- In a terminal, a key that the shell needs.

<!-- topic: settings.shortcuts.terminal os=linux -->
### Two keys on Linux

On Linux an action can have a second key, under **In a terminal**. There the plain <kbd>Ctrl</kbd> keys belong to the program that runs, so
this one needs <kbd>Ctrl</kbd> and <kbd>Shift</kbd> together.

The keys Kairo starts with are in [01-shortcuts.md](appendices/01-shortcuts.md#reference.shortcuts).

---

<!-- topic: settings.file-types -->
## Which files Kairo lists

The sidebar and the search show only files of the types in **Settings** › **Files**, under **File types**. Kairo starts with
notes, logs, tables, configuration files, diagrams and SQLite databases. The list, and what each type opens as, is in
[04-file-types.md](appendices/04-file-types.md#reference.file-types).

**If a file is not in the sidebar,** its type is the first thing to look at:

1. Write its ending in the field, for example `py`, and press <kbd>⏎</kbd>. You can write several, with commas.
2. Kairo reads your folders again. The new files are then in the sidebar.

**×** on a type takes it off the list. The files stay on your disk.

- **Index files with no extension** adds files such as `Makefile` and `LICENSE`.
- **Show hidden files** adds files and folders whose name starts with a dot. The key is <kbd data-key="showHidden">⌘⇧.</kbd>.

<!-- topic: settings.file-types.exclude -->
### Leave files out

Under **Excluded from the index**, write the name of a folder or a pattern, such as `out` or `*.bak`, and click **Add**. A line below says
how much it takes out before you add it. Kairo does not look at a `.gitignore`, but it does look at a file named `.ignore`.

**Index usage**, on the same page, shows which folders take the most space. Each folder inside the ones you added has an **Exclude** button.

Some folders are always left out, such as `.git`, `node_modules`, `build`, `dist` and `target`:
[the whole list](appendices/04-file-types.md#reference.file-types.left-out).

---

## What’s next

- [03-settings.md](appendices/03-settings.md#reference.settings): every setting and the value it has at first
- [06-logs-and-highlighting.md](06-logs-and-highlighting.md#logs.rules): your own colours for logs
- [10-terminals.md](10-terminals.md#terminals.look): the look of the terminals
