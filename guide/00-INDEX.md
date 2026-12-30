---
title: "Kairo Guide"
description: "What Kairo is, and where to read about each part"
order: 0
reviewed: 1.9.0 603a0f2b
---

<!-- topic: guide.index -->
# Kairo Guide

Kairo keeps your notes, logs and terminals in one window, on macOS and Linux. It finds things in your folders as you type, and it connects
to your servers with the `ssh` program of your system. Files and terminals are tabs of the same window.

---

<!-- topic: guide.pages -->
## The pages

| Page | What it holds |
| --- | --- |
| [01-concepts.md](01-concepts.md) | Folders and the index, hosts and sessions, where Kairo keeps things |
| [02-getting-started.md](02-getting-started.md) | Install Kairo, add a folder, open one file, write a note, open a terminal |
| [03-the-window.md](03-the-window.md) | The title bar, the sidebar, labels, tabs, the buttons over a document, panes, several windows |
| [04-finding-things.md](04-finding-things.md) | The search field, **Find** in many files, replacing with a way back |
| [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md) | Previews, footnotes and formulas, Mermaid and PlantUML diagrams, slides, export |
| [06-logs-and-highlighting.md](06-logs-and-highlighting.md) | Following a log, large files, colours for what matters |
| [07-tables.md](07-tables.md) | CSV, JSON lists and Excel: sort, filter, group; change a CSV file |
| [08-code.md](08-code.md) | Definitions, references, renaming, the outline, stack traces, comparing two texts |
| [09-tools.md](09-tools.md) | Reading a value, converting, making a password, the Regex Checker |
| [10-terminals.md](10-terminals.md) | Shells on this computer and on hosts: copy, paste, find, several at once |
| [11-ssh-hosts.md](11-ssh-hosts.md) | The host list and your ssh config, passwords, jump hosts, tunnels, debugging |
| [12-remote-files.md](12-remote-files.md) | The files of a host and of FTP servers: look around, upload, download |
| [13-running-commands.md](13-running-commands.md) | Commands in a note, and the `kairo` command |
| [14-macros-and-aliases.md](14-macros-and-aliases.md) | Lines you send often, under a name or a key; secrets in them |
| [15-databases.md](15-databases.md) | SQLite and PostgreSQL: reading, changing, saved queries, how tables point to each other |
| [16-session-logs.md](16-session-logs.md) | What is kept of a session, reading it, playing it again |
| [17-make-it-yours.md](17-make-it-yours.md) | Themes, fonts, shortcuts, file types |
| [18-coming-from-skein.md](18-coming-from-skein.md) | Bring things over from Skein, and what has another place or key |
| [19-when-something-is-wrong.md](19-when-something-is-wrong.md) | Not found, read-only, text not saved, no connection, a backup, a new computer |
| [20-whats-new.md](20-whats-new.md) | What changed in each version |

---

<!-- topic: guide.orders -->
## Where to begin

- **You read notes and logs:** [02-getting-started.md](02-getting-started.md), [03-the-window.md](03-the-window.md),
  [04-finding-things.md](04-finding-things.md), then [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md) and
  [06-logs-and-highlighting.md](06-logs-and-highlighting.md).
- **You connect to machines:** [02-getting-started.md](02-getting-started.md), [03-the-window.md](03-the-window.md),
  [11-ssh-hosts.md](11-ssh-hosts.md), then [10-terminals.md](10-terminals.md) and [12-remote-files.md](12-remote-files.md).
- **You read code or tables:** [02-getting-started.md](02-getting-started.md), then [08-code.md](08-code.md) or
  [07-tables.md](07-tables.md).
- **You used Skein:** [18-coming-from-skein.md](18-coming-from-skein.md) first.

---

<!-- topic: guide.tasks -->
## I want to…

| Task | Where |
| --- | --- |
| Find and replace in one file, or in many | [In one file](04-finding-things.md#search.one-file), [in many](04-finding-things.md#search.replace) |
| Find a file again by a label | [03-the-window.md](03-the-window.md#window.labels) |
| Give a note to someone without Kairo | [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md#markdown.export) |
| Keep a password, or forget it | [11-ssh-hosts.md](11-ssh-hosts.md#hosts.passwords) |
| Make production hosts stand out | [11-ssh-hosts.md](11-ssh-hosts.md#hosts.folders) |
| Reach something behind a host | [Jump hosts](11-ssh-hosts.md#hosts.jump-hosts), [tunnels](11-ssh-hosts.md#hosts.tunnels) |
| Change a file on a host | [12-remote-files.md](12-remote-files.md#remote-files.change) |
| Type in several terminals at once | [10-terminals.md](10-terminals.md#terminals.broadcast) |
| Restart a service with `sudo` by one click | [14-macros-and-aliases.md](14-macros-and-aliases.md#macros.secrets) |
| Change a row, and be able to take it back | [15-databases.md](15-databases.md#databases.commit) |
| See what I did on a host last week | [16-session-logs.md](16-session-logs.md) |
| Move Kairo to another computer | [19-when-something-is-wrong.md](19-when-something-is-wrong.md#help.move) |

---

<!-- topic: guide.appendices -->
## To look things up

| Page | What it holds |
| --- | --- |
| [01-shortcuts.md](appendices/01-shortcuts.md) | Every key, on a Mac and on Linux |
| [02-commands.md](appendices/02-commands.md) | Every command of the search field |
| [03-settings.md](appendices/03-settings.md) | Every setting and its default |
| [04-file-types.md](appendices/04-file-types.md) | The files Kairo lists, and what it opens them as |
| [05-regex-engines.md](appendices/05-regex-engines.md) | The engines of the Regex Checker and how they differ |
| [06-command-line.md](appendices/06-command-line.md) | The `kairo` command |
