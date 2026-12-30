---
title: "How Kairo works"
description: "Folders and the index, tabs, hosts and sessions, and where Kairo keeps things"
order: 1
reviewed: 1.14.0 0fb6224f
---

<!-- topic: concepts.overview -->
# How Kairo works

Kairo works with two things: folders on this computer, and hosts you connect to. You choose the folders. The hosts come from your ssh
config. Whatever you open, a file or a terminal, becomes a tab.

---

<!-- topic: concepts.index -->
## Folders and the index

Kairo reads the folders you add and keeps a copy of their text in an index. That is why the search field answers while you type.

- **Your files stay where they are.** Kairo changes one only when you do: when you save it, rename it or replace text in it.
- **The index follows.** When a file changes, Kairo notices and reads it again. It also goes through all folders at every start and every
  five minutes.
- **Removing a folder** from Kairo removes it from the index and the sidebar. Its files stay on the disk.

<!-- topic: concepts.index.files -->
### Which files are in it

Kairo lists the types it knows: text, Markdown, logs, JSON, YAML, CSV, configuration files, Excel files, SQLite databases, and PlantUML and
Mermaid diagrams. You can add other types in **Settings** › **Files**.

These are left out:

- Folders that programs fill by themselves, such as `.git`, `node_modules`, `build` and `target`.
- Hidden files, until you turn on **Show hidden files**.
- What an `.ignore` file lists, and what you exclude in **Settings** › **Files**. A `.gitignore` file has no say.

Some files are listed, but their text is not in the index:

- Files that usually hold secrets, such as `.env` or `prod.env` and private keys. Most of them are not listed at first either:
  [04-file-types.md](appendices/04-file-types.md).
- SQLite databases. You can open them.
- Files over 10 MB, except Excel files. They can still be searched: Kairo then reads the end of the file itself.

---

<!-- topic: concepts.tabs -->
## Tabs and panes

A tab holds one thing: a file, a terminal, the files of a host, a database. A pane is a part of the window with its own row of tabs. Files
and terminals can stand side by side in any order.

Your tabs come back at the next start. A terminal tab connects when you first show it.

[03-the-window.md](03-the-window.md) has the details.

---

<!-- topic: concepts.hosts -->
## Hosts and sessions

A **host** is a machine you connect to. Kairo reads your hosts from `~/.ssh/config` and follows the file when it changes. It does not write
to it unless you allow that. You can also keep hosts in Kairo only.

A **session** is one connection to a host, or one shell on this computer. Kairo starts the `ssh` program of your system for it. So your
keys, your ssh agent (the program that holds your unlocked keys) and your ssh config work as they do in any other terminal.

What Kairo adds to a host, such as a folder of the host list, a colour or an icon, is kept in Kairo and never written to the ssh config.

<!-- topic: concepts.logs -->
### What a session leaves behind

Kairo keeps the output of every session, for 90 days and up to 5 GB in all. You can read it, search it and play it again:
[16-session-logs.md](16-session-logs.md).

> [!WARNING]
> The output is what the screen showed. A password you type where you can see it is in it too. You can turn this off in **Settings** ›
> **Terminal** with **Log every session**, or for one host with **Log sessions** in its details.

---

<!-- topic: concepts.data -->
## Where Kairo keeps things

Most of it is in one folder of your user account:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/oculus` |
| Linux | `~/.local/share/oculus` |

It holds:

- `index.db`: the list of your folders, and the index with the text of your files. If it is gone, add your folders again.
- `labels.db`: your labels, and which files have them. `backups` has copies from the last days it changed, seven at most.
- `config.toml`: which files are indexed, and the shortcuts you changed.
- `session.json`: which windows were open.
- `recovery`: the text of documents you have not saved, so that it comes back after a crash.
- `replace-journal`: the originals of files changed by **Replace All**, for seven days.
- `sessions`: your hosts, macros, tunnels, saved queries, the look of the terminals and the logs of your sessions.

Three things are elsewhere:

- **Your tabs, with the SQL you typed in them, and how Kairo looks:** the theme in use, the fonts of your notes, the highlight rules for
  files and other choices in **Settings** are in the storage that the system gives to the app. A copy of the folder does not have them.
- **Passwords** are only in the keychain, the place where your system keeps them. On macOS that is the Keychain. On Linux it is a Secret
  Service, a program such as GNOME Keyring or KWallet. Without one, Kairo cannot keep passwords. It never writes one to a file.
- **Your ssh config and keys** stay in `~/.ssh`.

---

## What’s next

- [02-getting-started.md](02-getting-started.md): the first folder, the first search, the first terminal
- [04-finding-things.md](04-finding-things.md): the search field and **Find**
- [11-ssh-hosts.md](11-ssh-hosts.md): hosts, passwords, jump hosts and tunnels
