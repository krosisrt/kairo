---
title: "The window"
description: "The title bar, the sidebar, tabs, panes, and several windows"
order: 3
reviewed: 1.14.0 0fb6224f
---

<!-- topic: window.overview -->
# The window

A Kairo window has a title bar at the top, a sidebar on the left, and your tabs in the rest. Everything you open is a tab: a file, a
terminal, the files of a host, a database. Tabs can stand side by side in panes, and you can have several windows.

---

<!-- topic: window.title-bar -->
## The title bar

The search field is in the middle. <kbd data-key="searchField">⌘K</kbd> takes you there.

These buttons are always on the right:

- <i data-icon="panel-left"></i> **Toggle sidebar** hides the sidebar or brings it back. The key is <kbd data-key="toggleSidebar">⌘B</kbd>.
- <i data-icon="columns-2"></i> **New Pane on the Right** splits the window. The arrow beside it,
  <i data-icon="chevron-down"></i> **Layouts**, has more ways to do it.
- <i data-icon="settings"></i> **Settings** opens the settings in a window of their own.

Others come and go with the tab in front:

- <i data-icon="git-compare"></i> **Compare the two files** is there when two panes show a file each, neither of them an Excel
  file, and you are not in a terminal.
- <i data-icon="radio-tower"></i> **Broadcast: type in all the tabs** is there with a terminal in front, and stays while it is on. What you
  type then goes to the other terminals of the window too: [Type in several terminals at once](10-terminals.md#terminals.broadcast).
- <i data-icon="zap"></i> **Macro bar** and <i data-icon="folder-open"></i> **The host’s files** are there with a terminal in front.
- <i data-icon="zap"></i> **Query bar** is there with a database in front. It shows or hides the bar with your
  [saved queries](15-databases.md#databases.queries).

To move the window, drag an empty part of the title bar. Double-click there to make the window as large as it can be, and again to bring it
back.

<!-- topic: window.notices -->
### When something needs you

Small labels appear beside the buttons, only while there is a reason. Click one to see what it is about and what you can do.

| Label | Why it is there |
| --- | --- |
| **2 disconnected** | Terminals that lost their connection, or could not make one |
| **1 notice** | Terminals with a notice that you have not seen |
| **tunnels 1/2** | Not every tunnel is up: one failed or is connecting again |
| **1 missing** | An indexed folder, or a file you follow, is gone |
| **2 logs updated** | Logs that you follow have new lines |
| **Update 1.14.0** | A new version of Kairo |
| **3 unsaved** | Files with changes that are not saved |

In a narrow window they get shorter, and then become one label with a number.

The whole title bar takes a colour when the host in front is in a folder of the host list with **Warn in the title bar** on. The name of the
folder is then on the left. [Folders](11-ssh-hosts.md#hosts.folders) says how to set this.

---

<!-- topic: window.sidebar -->
## The sidebar

The sidebar has three views. Their names are at its top.

- **Hosts** lists the machines you connect to, and your tunnels. Click a host to connect. The small
  <i data-icon="square-terminal"></i> **Local shell** button at the bottom opens a terminal on this computer.
- **Files** lists the folders that Kairo indexes. Click a file to open it. At the bottom are <i data-icon="file-plus"></i> **New document**
  and a **+** with **Add Folder…**, **Refresh Index** and **Index Usage…**.
- **Find** looks for text in many files, and can replace it. <kbd data-key="findInFiles">⌘⇧F</kbd> opens it.

In **Hosts** and in **Files**, what you use most can be pinned to the top of the list.

The line at the bottom of **Files** says how many files are indexed. Its dot is orange while Kairo reads your folders, and green when it has
finished.

**To change the width,** drag the sidebar's right edge. Double-click the edge to go back to the usual width.

**In a window narrower than 1000 pixels,** the sidebar hides by itself, and it comes back when the window is wider. You can still open it:
it then lies over your tabs, and closes when you pick a file.

<!-- topic: window.labels -->
### Labels

A label is a name with a colour that you give to files, to find them and to tell them apart. A file can have several.

**To label a file,** right-click it in the sidebar, or its tab, and point at **Labels**. Choose one, or **New Label…**. With the file
open, <i data-icon="tag"></i> **Add a label** beside its name does the same. When the file has labels, their names are there instead.

- **In the lists** a labelled file has a dot for each label, three at most and then a number. Its tooltip has all the names.
- **Its tab and its page** take the colour of its highest label.
- **Labels,** in **Files** under what you pinned, lists them all with their number of files. Click one to see only its files, and again to
  see all.
  With <kbd>⌘</kbd> (<kbd>Ctrl</kbd> on Linux) you can choose several: a file must then have all of them.
- **In a search,** `label:runbook` looks only at files with that label:
  [04-finding-things.md](04-finding-things.md#search.labels).

**To change a label,** right-click it in that list: its name, its **Colour**, and its **Tint**, which is how much of the colour its pages
take. **Settings** › **Labels** has all of them on one page. There you can also drag them into another order, and choose how much colour you
want to see: **Dots only**, **Dots, tab and page** or **The whole row too**.

Kairo keeps the labels in its own data and never writes them into your files. They stay with a file that you rename or move, in Kairo or
outside it. If Kairo cannot tell where a file went, **Settings** › **Labels** lists it under **Files not found**. **Find…** lets you show
the file, and **Forget** drops its labels.

---

<!-- topic: window.tabs -->
## Tabs

What you open becomes a tab of the pane you are in. A file that is already open in that pane is shown, not opened again.

<i data-icon="plus"></i> **Open in a new tab,** after the last tab, has what you can open in that pane: a new document, a terminal, one of your
hosts or databases, or the tab you closed last.

**To move between tabs,** use <kbd data-key="nextTab">⌃⇥</kbd> and <kbd data-key="previousTab">⌃⇧⇥</kbd>, or <kbd data-key="tab1">⌘1</kbd>
to <kbd data-key="tab9">⌘9</kbd> for the first nine. When the row is too short for all of them, a button with their number appears at its
left. It lists them all.

**The icon says what a tab holds:** blue for a document, or the colour of its label, green for a terminal or the files of a host,
purple for a database. A shell on your own machine has a prompt, one on a host has a server. If you gave the host a **Tab colour** in its
details, the icon has that one.

**The marks on a file's tab:** a dot means changes that are not saved. An eye in place of the file's icon means that the tab shows a preview.

<!-- topic: window.tabs.close -->
### Closing and reopening

Click the **×** of a tab, click the tab with the middle button, or press <kbd data-key="closeTab">⌘W</kbd>.
<kbd data-key="reopenClosed">⌘⇧T</kbd> brings back the last tab you closed, then the one before it, up to 30.

- **Files with changes that are not saved:** Kairo asks before it closes one. With **Auto-save on focus loss** on in **Settings** ›
  **General** it saves the file, and asks only for a document without a name.
- **Terminals:** one closes without a question. Several connected ones at once ask first.
- **Databases:** Kairo asks if a change waits for **Commit**. If you close the tab all the same, the change is rolled back.

At the next start your tabs are there again. Documents without a name, the Regex Checker, this guide and replays of a session are not kept.
Only after a crash does the text of a document without a name come back. The SQL in the tab of a database is there again too:
[Run SQL](15-databases.md#databases.sql).

<!-- topic: window.tabs.menu -->
### The menu of a tab

Right-click a tab for the rest:

- **Pin Tab** keeps the tab at the start of the row, as an icon. A pinned tab has no ×, and **Close Others** and **Close All** leave it
  alone.
- **Move to Pane** and **Move to New Window** take the tab elsewhere.
- **Compare With** puts a file beside another open file, its saved version or the clipboard.
- **Reveal in Sidebar** shows where a file is.

---

<!-- topic: window.toolbar -->
## The buttons over a document

Above a file there is a row with its path and some buttons: the toolbar of the document. The buttons depend on the kind of file. For a text
there are, for example, <i data-icon="search"></i> **Find in file** and <i data-icon="text-wrap"></i> **Enable text wrap**, for a Markdown
note also <i data-icon="eye"></i> **Open preview in another pane**. Rest the pointer on a button to read what it does.

In a narrow pane they are behind <i data-icon="ellipsis"></i> **More actions**.

---

<!-- topic: window.panes -->
## Panes

A pane has its own row of tabs. New tabs open in the pane you used last.

**To make one:**

- <kbd data-key="split">⌘\\</kbd> makes a pane on the right, <kbd data-key="splitDown">⌘⇧\\</kbd> makes one below. In a text that key goes
  to the matching bracket instead: use the command **New Pane Below** there.
- Drag a tab to an edge of a pane, or drag a file or a host there from the sidebar.

With a file in front, the new pane shows the same file again. A terminal cannot be shown twice: it moves to the new pane, and if it is the
only tab, it is opened a second time.

There is no fixed number of panes, but each needs some room. Where a new one would be too small, a dragged tab shows **No room**.

**To arrange them,** open <i data-icon="chevron-down"></i> **Layouts** and choose one, for example **Two Columns** or **Grid 2 × 2**. No tab
is closed: with fewer panes than before, the tabs of the others go to the last one. **Even Sizes** gives all panes the same share.

**To change a size,** drag the line between two panes. Double-click it to make them even.

**To move a tab,** drag it to another row or into the middle of another pane.

**To go to a pane,** click in it, or use <kbd data-key="focusLeft">⌥⌘←</kbd> <kbd data-key="focusRight">⌥⌘→</kbd>
<kbd data-key="focusUp">⌥⌘↑</kbd> <kbd data-key="focusDown">⌥⌘↓</kbd>. <kbd data-key="pane1">⌃⌘1</kbd> to <kbd data-key="pane4">⌃⌘4</kbd> go
to the first four.

**To close one,** close its last tab. The command **Close Pane** closes all its tabs at once.

When the window gets too small for its columns or rows, some of them fold into a strip at the side, such as **+1**. Click the strip to see
the next one.

---

<!-- topic: window.windows -->
## Several windows

<kbd data-key="newWindow">⌘⇧N</kbd> opens another window. Each window has its own tabs and panes. Your folders, hosts and settings are the
same in all of them.

**To take a tab to another window,** drag it out. Over another Kairo window it moves there; anywhere else it gets a window of its own. A
connected terminal stays connected. Kairo asks to save a file with changes first. A document without a name, the files of a host, a
database, a replay, the Regex Checker and this guide stay in their window.

**Copy to New Window,** in the tab's menu, leaves the tab where it is. For a terminal it opens the host again.

**When you quit,** Kairo asks one question for all windows together if there is something to lose: files that are not saved, database
changes that wait for **Commit**, a transfer that still runs, or more than one connected terminal. The windows that were open come back at
the next start.

---

<!-- topic: window.help -->
## Help

This guide opens in a tab beside your work. The tab has the pages on the left, with a search, and Back and Forward at the top.

- <kbd data-key="helpHere">F1</kbd>, or **Help Here** in the **Help** menu, opens the part about what is in front: a table, a terminal, a
  host's files, the Library. While a program such as `htop` or `vim` fills a terminal, the key goes to that program, so use the menu.
- **Kairo Guide**, **Keyboard Shortcuts** and **What’s New** are in the same menu.
- The search field (<kbd data-key="searchField">⌘K</kbd>) lists parts of the guide below files and commands.
- **Settings** › **About** has links to the guide, to what is new and to the keys.

---

<!-- topic: window.linux os=linux -->
## The title bar on Linux

On Linux the title bar also has what a Mac shows elsewhere:

- **Close**, **Minimise** and **Maximise** are at the left.
- <i data-icon="menu"></i> **Menu**, beside them, has the menus that a Mac has at the top of the screen. <kbd>F10</kbd> opens it, or
  <kbd>Alt</kbd> pressed alone. In a terminal both keys go to the program there.

Where the desktop uses Wayland, a tab dragged out always gets a new window, because Kairo cannot see where its other windows are.

---

## What’s next

- [01-shortcuts.md](appendices/01-shortcuts.md): every key, on a Mac and on Linux
- [02-commands.md](appendices/02-commands.md): every command, for the search field
