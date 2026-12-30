---
title: "Getting started"
description: "Install Kairo, add a folder, find something, open a terminal"
order: 2
reviewed: 1.14.0 0fb6224f
---

<!-- topic: start.overview -->
# Getting started

This page takes you from the installation to a note and a terminal side by side.

---

<!-- topic: start.install -->
## Install Kairo

<!-- topic: start.install.mac os=mac -->
### On a Mac

You need macOS 13 or later and a Mac with Apple silicon.

1. Get the `.dmg` file from the latest release, on Kairo’s page on GitHub, and open it.
2. Drag Kairo to **Applications**.
3. Start it from there.

<!-- topic: start.install.linux os=linux -->
### On Linux

You need Debian 12, Ubuntu 24.04 or a later version, on an x86-64 computer. The
latest release, on Kairo’s page on GitHub, has two forms. Take the package if you are not sure:

- **A `.deb` package,** which you install with `sudo apt install ./` and the name of the file. It brings the ssh client along if you do not
  have one.
- **An AppImage,** which is one file. Make it executable with `chmod +x` and its name, then start it.

On Linux the menus, such as **Edit** and **Tools**, are behind <i data-icon="menu"></i> **Menu** at the left of the title bar.

---

<!-- topic: start.first-steps -->
## The first steps

<!-- topic: start.add-folder -->
### Add a folder

1. Choose **Files** at the top of the sidebar.
2. Click the **+** at the bottom, then **Add Folder…**
3. Choose a folder with your notes or logs, for example `~/notes`.

Kairo reads the folder. The line at the bottom of the sidebar shows how far it is, and then how many files there are. Click a file to open
it.

You can add as many folders as you like. If you add a folder that contains one you added before, the two become one.

<!-- topic: start.one-file -->
### Open one file without its folder

Drag it onto the window. It opens in a tab, and you can change it. Its folder is not added.

<!-- topic: start.find -->
### Find something

1. Press <kbd data-key="searchField">⌘K</kbd>.
2. Type a word. A list shows files, folders, hosts and commands with that name. The sidebar shows the files that contain the word.
3. Choose a line of the list with <kbd>↑</kbd> and <kbd>↓</kbd>, and press <kbd>⏎</kbd>. Without a choice, <kbd>⏎</kbd> opens the file with
   exactly that name, or else the first place where the word is.

<!-- topic: start.new-document -->
### Write a note

<kbd data-key="newDocument">⌘N</kbd> makes a new document in your first folder and opens it, with the cursor in it: just type.
<kbd data-key="save">⌘S</kbd> saves. To give the document another name afterwards, press <kbd data-key="saveAs">⌘⇧S</kbd> for
**Save As…**

The file is named after the day, such as `note_20270131.txt`. The next one that day is `note_20270131_2.txt`. You can change this under
**New document** in **Settings** › **General**:

- **Default path** is the folder for new documents.
- **Name template** is their name. For Markdown notes with the time in their name, choose **Custom…** and write
  `note_{YYYY}{MM}{DD}_{HH}{mm}.md`.

<!-- topic: start.terminal -->
### Open a terminal

- **On this computer:** press <kbd data-key="newTerminal">⌘T</kbd>.
- **On a host:** choose **Hosts** in the sidebar and click the host. The hosts of your `~/.ssh/config` are already there.
- **On a host that is not in the list:** press <kbd data-key="searchField">⌘K</kbd>, type an address such as `anna@web1.example.com`, and
  press <kbd>⏎</kbd>.

The first time you connect to a host, ssh asks whether you trust its key. It asks for a password the same way, in the terminal.

<!-- topic: start.side-by-side -->
### Put them side by side

Drag the tab of the terminal to the right edge of the window. The terminal gets a pane of its own, and the note stays on the left.

---

<!-- topic: start.updates -->
## Updates

<!-- topic: start.updates.mac os=mac -->
### On a Mac

Kairo looks for a new version when it starts and once a day. When there is one, a label in the title bar says so. Kairo asks before it
installs anything.

To look right away, choose **Check for Updates…** in the Kairo menu. To stop the daily look, turn off **Check for updates automatically** in
**Settings** › **General**.

<!-- topic: start.updates.linux os=linux -->
### On Linux

Kairo does not update itself. For a new version, download the package or the AppImage again.

If Kairo came from a package repository, the system installs a new version while Kairo is closed. A label in the title bar tells you that
one is waiting.

---

## What’s next

- [01-concepts.md](01-concepts.md): what the index holds, and where Kairo keeps things
- [03-the-window.md](03-the-window.md): the sidebar, tabs and panes
- [04-finding-things.md](04-finding-things.md): all that the search field can do
- [11-ssh-hosts.md](11-ssh-hosts.md): your hosts, their passwords and tunnels
