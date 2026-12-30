---
title: "Settings"
description: "Every setting of every page: what it does, and what it is before you change it"
order: 103
reviewed: 1.14.0 0fb6224f
---

<!-- topic: reference.settings -->
# Settings

<kbd data-key="settings">⌘,</kbd> opens the settings. They are listed here page by page, in the order of the window. "At first" is the value
that Kairo starts with. For how to use them, see [17-make-it-yours.md](../17-make-it-yours.md#settings.overview).

---

<!-- topic: reference.settings.general -->
## General

| Setting | What it does | At first |
| --- | --- | --- |
| **Font size** | The text you edit, also SQL, and the preview. 10 to 24 | 13 px |
| **Line height** | The space between lines in the editor, also of SQL. 1.0 to 2.5 | 1.6 |
| **Tab size** | How many spaces wide a tab is. 1 to 8 | 4 |
| **Tab widths to choose from** | What **Tab width** over a document offers. Numbers from 1 to 16, ten at most | 2, 4, 6, 8 |
| **Code folding** | Lets you fold parts of a file | On |
| **Auto-save on focus loss** | Saves a file when you leave its text, also for another tab or another app. A new document without a name is not saved | Off |
| **Auto-save every** | Saves all files with changes every 1, 2, 5, 10, 15 or 30 minutes, without a question. It leaves alone: a file that changed or was deleted on disk, a document without a name, and changes that came back after Kairo closed without saving | Never |
| **Default path** | The folder of new documents | The first indexed folder |
| **Name template** | The name of new documents. **Custom…** lets you write your own. Without a dot in the name, Kairo adds `.txt` | `note_{YYYY}{MM}{DD}` |
| **Sort by** | The order of files: **Name**, **Type (extension)**, **Size** or **Date modified** | **Name** |
| **Order** | **↑ Ascending** or **↓ Descending** | Ascending |
| **Default width**, **Min width**, **Max width** | The width of the sidebar, from 180 to 360 pixels | 260, 180, 360 |
| **Show in the sidebar** | A list of your newest files, in **Files** | Off |
| **Files listed** | How many: 5, 8, 12 or 20 | 8 |
| **Include git repositories** | Also files in folders under git | Off |
| **Folders** | Where the newest files are looked for. The folder has to be indexed | `~/Downloads`, `~/Documents` |
| **Toolbar position** | The toolbar of a document: **Top** or **Bottom** | Top |
| **Collapse toolbar at** | The share of the width that the buttons may take before they fold into one | 25 % |
| **Check for updates automatically** | Mac only. Looks for a new version at the start and once a day, and asks before it installs | On |
| **The kairo command** | Mac only. **Install** puts the [command](06-command-line.md) in `/usr/local/bin/kairo`, **Remove** takes it away | Not installed |

In **Name template**, `{YYYY}`, `{MM}` and `{DD}` are the date, `{MMM}` the month as `JAN`, `FEB` or `MAR`, `{HH}`, `{mm}` and `{ss}` the
time, `{ms}` six digits for a part of the second, and `{ts}` the time as one long number. For Markdown notes, end it with `.md`.

---

<!-- topic: reference.settings.appearance -->
## Appearance

This page is for the window and your notes. The terminals have their own, in **Terminal**.

| Setting | What it does | At first |
| --- | --- | --- |
| **Appearance** | **System**, **Light** or **Dark** | System |
| **Window opacity** | Mac only. 0 to 100 %. At 100 % nothing of the desktop shows through | 30 % |
| **Text strength** | The text of the window, from **Softest** to **Strongest** | Normal |
| **Accent** | The colour of the active pane and of buttons that are on | Slate |
| **Notes as opaque as the window**, **Notes opacity** | Mac only. The same for the editor and the preview | As the window |
| **Text font** | The preview of a note | The system’s |
| **Code font** | The editor, code and the compare view | The system’s |
| **Size** | The same setting as **Font size** in **General** | 13 px |
| **Scheme** | **Follow the interface** or **One scheme** | Follow the interface |
| **With a dark interface**, **With a light interface** | The scheme for each | Graphite Dark, Graphite Light |
| **Background** | Of the notes: **The window’s** or **The scheme’s** | The scheme’s |
| **Code colours** | **Kairo classic** or **From the scheme** | From the scheme |
| **Diagrams** | **Follow the notes**, **Light** or **Dark**, and a theme for Mermaid and for PlantUML in each | Follow the notes |
| **Adjust** | Your own **Background**, **Text**, **Cursor** and **Selection** in the scheme shown | The scheme’s |
| **Minimum contrast** | Makes dim text lighter or darker: **Off**, **3:1**, **4.5:1** or **7:1** | Off |
| **Colours 0–15** | The sixteen colours of the scheme. The code colours are made from them | The scheme’s |
| **Colours 16–255** | **Standard** or **From the scheme**. Your notes do not use them | Standard |

**Your schemes**, under **Colours**, has **Import…**, **Save as scheme…** and **Export…**, and a delete button for a scheme of your own. The
tab **Themes** has **Save current look…**, **Import…**, **Apply**, **Export…** and **Delete**.

---

<!-- topic: reference.settings.shortcuts -->
## Shortcuts

Every key of Kairo, and what the mouse does with a key held. The usual ones are in [01-shortcuts.md](01-shortcuts.md#reference.shortcuts), and
[17-make-it-yours.md](../17-make-it-yours.md#settings.shortcuts) says how to change them.

---

<!-- topic: reference.settings.files -->
## Files

| Setting | What it does | At first |
| --- | --- | --- |
| **Indexed folders** | Your folders. Drag them to change their order, **Edit** to choose another folder, **Remove** to take one out. The files stay on the disk | None |
| **File types** | The files that Kairo lists and searches | See [04-file-types.md](04-file-types.md#reference.file-types) |
| **Index files with no extension** | Also files such as `Makefile` | Off |
| **Show hidden files** | Also files and folders whose name starts with a dot | Off |
| **Excluded from the index** | Names and patterns to leave out. <i data-icon="regex"></i> **Regular expression** takes the text as one | None |
| **Index usage** | What takes the space: **Largest folders**, **All folders**, **Repeated names**, **File types**. **Exclude** leaves one out | |

---

<!-- topic: reference.settings.labels -->
## Labels

[Labels](../03-the-window.md#window.labels) says what they are. A change here counts at once, in every window.

| Setting | What it does | At first |
| --- | --- | --- |
| **Colour** | **Dots only**, **Dots, tab and page**, or **The whole row too** | Dots, tab and page |
| **Labels** | The name, the colour and the tint of each. Drag one by its handle to change the order: the highest label of a file gives it its colour | None |
| **Files not found** | Files with labels that are not at their place. Shown only when there are some | |

---

<!-- topic: reference.settings.highlighting -->
## Highlighting

[06-logs-and-highlighting.md](../06-logs-and-highlighting.md#logs.rules) explains the rules.

| Setting | What it does | At first |
| --- | --- | --- |
| **Syntax highlight** | Colours of code | On |
| **Rainbow CSV** | A colour for each column of a CSV file | On |
| **Indent rainbow** | A colour for each step of the indent | Off |
| **On-the-fly highlight** | Lets you mark a selected word with a key | On |
| **Global highlights** | Rules for every file. **Bring back the built-in rules you removed** is there once you removed one | 18 rules |
| **Also in tables** | The rules colour tables too | On |
| **Also in rendered Markdown** | The rules colour the preview of a note too | Off |
| **Per extension** | Rules for files with one extension | None |

---

<!-- topic: reference.settings.tools -->
## Tools

| Setting | What it does | At first |
| --- | --- | --- |
| **Toolbar buttons** | Up to 12 tools with a button in the toolbar of a document | None |
| **Run in** | Where **Run Selection in Terminal** runs: **This app**, or on a Mac another terminal program | This app |
| **Start in** | **The file’s indexed folder** or **The file’s own folder** | The indexed folder |
| **Open a new tab when a window is open** | For iTerm2 and WezTerm | On |
| **Ask before running more than one line, showing what will run** | **Always Run** in the question turns it off | On |
| **Value hints** | A label after a Unix time, a duration in ms or a count of bytes: **Off**, **In log files** or **Everywhere** | Off |
| **Show spaces, tabs, line endings…** | And characters that you cannot see | Off |
| **Regex Checker** | Which engines are there. Those that are not built in take a path of yours | |

---

<!-- topic: reference.settings.connections -->
## Connections

| Setting | What it does | At first |
| --- | --- | --- |
| **Read and followed** | How many hosts come from your ssh config. **Sync Now** reads it again | |
| **Let Kairo add and edit hosts in ~/.ssh/config** | Without it, Kairo only reads the file: [11-ssh-hosts.md](../11-ssh-hosts.md#hosts.ssh-config.write) | Off |
| **Downloads go to** | Where files from a host are saved | Your downloads folder |
| **Offer to set up shells that do not report their folder** | Lets Kairo offer to add a few lines to the shell's settings on a host | Off |
| **Store**, **Backups** | Kairo's own list of hosts. A copy is made each day that it changes, and the last 7 are kept | |
| **Move to another computer** | **Export…** and **Import…** for all hosts and their folders in the list, without passwords. [What an import changes](../11-ssh-hosts.md#hosts.edit). The rest: [19-when-something-is-wrong.md](../19-when-something-is-wrong.md#help.move) | |
| **Import from Skein** | Shown if Skein was used: [18-coming-from-skein.md](../18-coming-from-skein.md#skein.import) | |

---

<!-- topic: reference.settings.terminal -->
## Terminal

These are for all terminals. One host can have its own values for the sessions, in its **Details and Settings…**.

| Setting | What it does | At first |
| --- | --- | --- |
| **Reconnect when the connection drops** | Off: you reconnect yourself | Off |
| **Ask before a paste of several lines** | | On |
| **Keep-alive** | Seconds between the messages that keep a connection open. 0 leaves it to the ssh config | 0 |
| **Login prompts** | **In the terminal** or **In Kairo's dialog**, which can keep the password in the keychain | In the terminal |
| **Log every session** | Keeps what the screen shows, for 90 days and up to 5 GB. A password that shows on the screen is in it too | On |
| **Notices** | When a command ends in a tab that you do not see: **Mark the tab**, **Mark the tab and notify** or **Nothing** | Mark the tab |
| **Only commands longer than** | Seconds | 15 |
| **Quiet for** | Seconds without output before a running command gets a notice. 0 is never | 0 |
| **Prompt** | How your prompt ends, as a regular expression, for shells that do not report their commands | Empty |
| **Terminal font**, **Size** | 8 to 32 | JetBrains Mono if you have it, 13 |
| **Scheme** and **Adjust** | As in **Appearance**, for the terminals | Graphite |
| **Minimum contrast** | As in **Appearance** | 4.5:1 |
| **Terminal opacity** | Mac only | Same as the window |
| **Dim inactive split** | How far a terminal fades while another pane has the keyboard. Up to 60 % | 30 % |
| **Cursor shape** | **Block**, **Bar** or **Underline**. A program such as vim can show another one while it runs | Block |
| **Blinking cursor** | Off keeps the cursor still | On |
| **Rule sets** | Rules that colour the output | The built-in set |
| **Themes** | The colours and the font of the terminals | |

---

<!-- topic: reference.settings.other -->
## Library, Secrets and About

- **Library** has your macros, saved queries and aliases: [14-macros-and-aliases.md](../14-macros-and-aliases.md#macros.overview).
- **Secrets** has a **Name** and a **Value**, the buttons **Store**, **Is it stored?** and **Delete**, and the names of what is stored, each
  with what uses it. The value goes to the keychain of your system only. On Linux this needs a
  [Secret Service](../01-concepts.md#concepts.data). How to use them: [14-macros-and-aliases.md](../14-macros-and-aliases.md#macros.secrets).
- **About** has the version, **Kairo Guide**, **What’s New** and a link to the keys.

---

<!-- topic: reference.settings.config-file -->
## Settings without a page

Two are only in the file `config.toml` of [Kairo's folder](../01-concepts.md#concepts.data). They are for searching large files.

> [!WARNING]
> Quit Kairo before you change them. It reads the file when it starts, and later only when you change a setting.

| Name | What it does | At first |
| --- | --- | --- |
| `log_threshold_mb` | The text of a file larger than this, in MB, is not in the index. From 1 to 4096 | 10 |
| `stream_tail_mb` | How much of the end of such a file is searched, in MB. From 1 to 1024 | 20 |
