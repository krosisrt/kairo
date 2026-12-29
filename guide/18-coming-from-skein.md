---
title: "Coming from Skein"
description: "Bring over your hosts, macros and passwords, and find what has another place or key"
order: 18
reviewed: 1.13.0 b0e3096e
---

<!-- topic: skein.overview -->
# Coming from Skein

Kairo does what Skein does, in the same window as your files. This page is for people who have used the separate Skein app.

---

<!-- topic: skein.import -->
## Bring your things over

If Skein was used on this computer, Kairo offers this once, at the start. You can also do it later.

1. Quit Skein.
2. Open **Settings** › **Connections** and find **Import from Skein**. If it says that Skein is open, quit it and click **Look Again**.
3. Choose what to take.
4. Click **Import**.

You can take:

- **Hosts, with their folders, settings and pins**
- **Macros and aliases**
- **Saved queries**
- **Tunnels**
- **Highlight rules**
- **Colour schemes and themes**
- **Logs of past sessions** and **Passwords**, which you have to turn on yourself

At the end Kairo says what it added and what it left out. **Import More…** lets you go on.

<!-- topic: skein.import.rules -->
### What to expect

- **Skein's files are only read.** Skein works as before.
- **What Kairo has already stays as it is.** The import adds, and never replaces.
- **Settings that Skein still had for a host you removed there** are left out if Kairo has a host of that name.
- **A host that has another address in Kairo than in Skein** does not get the password that Skein kept for it. Kairo asks for it, and asks
  before it runs text there.
- **Open tabs, the layout and the histories** do not come along.
- **Old logs** come along as they are, but Kairo deletes logs after 90 days.
- **Writing to your ssh config** has to be allowed again. It is a switch on the same page.

<!-- topic: skein.import.passwords os=mac -->
### Passwords on a Mac

macOS asks for each password separately, because it belongs to another app. Type the password you log in to this Mac with, then choose
**Allow**. **Skip the Rest** stops the questions. Kairo asks for a password you left out at the next login.

---

<!-- topic: skein.moved -->
## What is in another place

| In Skein | In Kairo |
| --- | --- |
| The search palette | The search field at the top. It finds files too |
| The number of sessions in the title bar | Click in the empty search field: it lists the open sessions |
| Layouts and themes among the commands | Layouts are behind the arrow of the split button, themes in **Settings** |
| **Open Logs in Kairo** | The text of a session opens in a tab of the same window |
| The settings of the app | **Connections**, **Terminal**, **Library** and **Secrets** in **Settings** |

The commands `skein list` and `skein run` are `kairo list` and `kairo run`. The Linux package also gives the old names, so that programs
which call them go on working.

---

<!-- topic: skein.keys -->
## Keys

Most keys for tabs, panes and terminals are the ones you know. These are different:

<!-- topic: skein.keys.mac os=mac -->
### On a Mac

| What it does | Key |
| --- | --- |
| New window | <kbd data-key="newWindow">⌘⇧N</kbd>. <kbd data-key="newDocument">⌘N</kbd> makes a document |
| The files of a host | <kbd data-key="hostFiles">⌘⇧E</kbd>. <kbd data-key="findInFiles">⌘⇧F</kbd> looks for text in many files |

<!-- topic: skein.keys.linux os=linux -->
### On Linux

In a terminal Kairo's keys have <kbd>Ctrl</kbd> and <kbd>Shift</kbd>, as in Skein. Keys with <kbd>Ctrl</kbd> alone go to the program there,
except `Ctrl+Tab` and `Ctrl+Space`. The files of a host are on <kbd data-key="hostFiles" data-in="terminal">⌘⇧E</kbd>.

You can change Kairo's keys in **Settings** › **Shortcuts**.

---

## What’s next

- [03-the-window.md](03-the-window.md): how files and terminals share a window
- [11-ssh-hosts.md](11-ssh-hosts.md): hosts, passwords and tunnels in Kairo
- [01-shortcuts.md](appendices/01-shortcuts.md): every key
