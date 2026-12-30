---
title: "Terminals"
description: "Open a terminal, copy, paste and search in it, type in several at once, and set its colours"
order: 10
reviewed: 1.14.0 0fb6224f
---

<!-- topic: terminals.overview -->
# Terminals

A terminal is a tab like any other. It holds a shell on this computer, a session on a host, or a command you chose. It can stand beside your
notes, and it stays connected while you look at something else.

---

<!-- topic: terminals.open -->
## Open a terminal

- **On this computer:** <kbd data-key="newTerminal" data-in="terminal">⌘T</kbd> opens your login shell in your home folder.
- **On a host:** click the host in **Hosts**. [11-ssh-hosts.md](11-ssh-hosts.md) is about hosts.
- **Beside the one you have:** <kbd data-key="split" data-in="terminal">⌘\\</kbd> makes a pane on the right,
  <kbd data-key="splitDown" data-in="terminal">⌘⇧\\</kbd> one below. [Panes](03-the-window.md#window.panes) says what goes into it.

To choose what goes into the new pane, use the command **Split with…**. It offers the same host again, a terminal that is open already, a
local shell, or any host. **Right** and **Below** say where, and <kbd>Tab</kbd> switches between them. An open terminal moves there and
stays connected.

<!-- topic: terminals.own-shells -->
### A shell or a command of your own

The **+** in **Hosts** has more than ssh:

- **New Local Shell…** is a shell on this computer with its own program, arguments, start folder and environment.
- **New Command…** is one command that runs in a terminal, for example `docker exec -it shop sh`.
- **New mosh Host…** connects with `mosh` in place of `ssh`. Mosh is a program for remote shells that copes better with weak or changing
  networks.

They stand in the list with your hosts, and a click opens them.

---

<!-- topic: terminals.copy -->
## Copy, paste and find

Select text with the mouse. <kbd data-key="terminalCopy" data-in="terminal">⌘C</kbd> copies it and
<kbd data-key="terminalPaste" data-in="terminal">⌘V</kbd> pastes. The right-click menu has the same, and **Select All**, which takes
everything you can scroll back to. A terminal keeps the last 10,000 lines. Older output is in the [log of the session](16-session-logs.md).

A program that uses the mouse, such as `htop`, gets the right-click itself. Hold <kbd>⇧</kbd> to have Kairo’s menu.

<!-- topic: terminals.paste -->
### Paste several lines

A pasted line break can run a command at once. So when the text has one, Kairo shows the first five lines and asks. **Paste** sends the
text, **Cancel** does nothing. To paste without the question, turn off **Ask before a paste of several lines** in **Settings** ›
**Terminal**, or **Confirm multi-line paste** in the details of one host.

Kairo removes control characters from what you paste, with or without the question.

<!-- topic: terminals.find -->
### Find in a terminal

<kbd data-key="terminalFind" data-in="terminal">⌘F</kbd> opens a field that searches what the terminal still holds. <kbd>⏎</kbd> goes to the
next match, <kbd>⇧⏎</kbd> to the one before, and <kbd>Esc</kbd> closes the field.

<!-- topic: terminals.paths -->
### Paths in a local terminal

In a terminal on this computer, hold <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>, and click a path. Kairo shows the file in Finder or in the file
manager. It does not open it. The path must exist, and may be relative to the current folder.

The right-click menu on a path has **Copy Full Path**, and **Open**, which opens the file with its usual program. **Open** is not there for
programs and scripts. **Copy Current Path** is about the folder the shell is in.

Web addresses cannot be clicked. Select one and copy it.

---

<!-- topic: terminals.bar -->
## The bar under a terminal

The bar says how the terminal is doing. From left to right, as far as there is room:

- **The state,** such as `connected`. Click it for how long it has been connected, **Copy the ssh Command**, and **Details and Settings…**
  of the host.
- **The current folder,** when Kairo knows it. A click shows it in the [Files panel](12-remote-files.md#remote-files.open), or for a local
  terminal in Finder or the file manager.
- **The command that is running,** with its time.
- **The way to the host,** when it goes through jump hosts.
- **The log:** where the output is kept, or why it is not.
- **The size** in columns and rows.

<!-- topic: terminals.notices -->
### Know when a command has ended

When a command that ran for more than 15 seconds ends in a tab you are not looking at, the tab gets a mark. The mark goes away when you look
at the tab. **Settings** › **Terminal** has this under **When a command ends in the background**:

- **Notices** can also send a notification of the system, or do nothing.
- **Only commands longer than** sets the seconds.
- **Quiet for** also marks a command that still runs but has printed nothing for that long. 0 turns this off.

For one command, right-click in its terminal and choose **Notify When Done**. It holds for this tab until you close it. The limit in seconds
counts here too.

Kairo knows that a command has ended when the prompt comes back. If it does not recognise your prompt, describe its end in **Prompt**. For
the exact end and the exit code, the shell has to report them: the details of a host have the lines for bash and zsh under
**Exact ends and exit codes (shell integration)**. You add them to the host yourself.

---

<!-- topic: terminals.broadcast -->
## Type in several terminals at once

<i data-icon="radio-tower"></i> **Broadcast: type in all the tabs** in the title bar sends what you type to every connected terminal of the
window. A banner says how many sessions receive it, and **Stop** in it ends it.

While it is on, each terminal tab has a small round button. Click it to leave that terminal out, or to take it in again. What you type in a
terminal that is left out goes only there.

- **A terminal you open meanwhile** is left out until you include it.
- **A tab from before a restart** joins when it connects.
- **Text that you paste** goes to all of them as well.
- **A macro** runs in each terminal that has it.

> [!WARNING]
> Terminals in hidden tabs receive it too. Look at the number in the banner before you type a command that changes something.

---

<!-- topic: terminals.disconnected -->
## When a session ends

The tab stays, with everything that was on the screen. A line in the terminal says what happened:

| Line | Meaning |
| --- | --- |
| `Session closed` | The shell ended normally, for example after `exit` |
| `Disconnected` | ssh could not connect, or the connection broke |
| `Ended with an error` | The last command or the shell ended with the error code shown |

Press <kbd>⏎</kbd> in the terminal to connect again, or <kbd data-key="closeTab" data-in="terminal">⌘W</kbd> to close the tab. When
connections broke, the title bar has a label with their number, and its menu reconnects one of them or all.

You get a new shell. What ran in the old one is not brought back. A program such as `tmux` on the host keeps your work running through a
broken connection.

With **Reconnect when the connection drops** on, Kairo connects by itself and counts down in the terminal. <kbd>⏎</kbd> connects at once,
<kbd>Esc</kbd> stops the attempts. [When a connection drops](11-ssh-hosts.md#hosts.reconnect) has the details.

<!-- topic: terminals.restart -->
### After a restart of Kairo

Your terminal tabs come back with Kairo. Each connects when you first show it, as a new session. The old output is not in the tab, but in
the [log of the session](16-session-logs.md).

---

<!-- topic: terminals.keys -->
## Keys

Kairo takes its own shortcuts and the keys of your macros and saved queries. Every other key goes to the program in the terminal. On Linux
the keys with <kbd>Ctrl</kbd> alone stay with the program, so `Ctrl+C` stops a command there. Only `Ctrl+Tab`, and `Ctrl+Space` after an
alias, are Kairo's.

[01-shortcuts.md](appendices/01-shortcuts.md) lists the keys Kairo uses in a terminal.

<kbd data-key="helpHere">F1</kbd> opens this guide, unless a program fills the whole terminal: the key then goes to that program.

---

<!-- topic: terminals.look -->
## Colours, font and highlighting

**Settings** › **Terminal** is for all terminals. A change shows at once in the open ones.

- **Fonts:** the font and its size, from 8 to 32.
- **Colours:** **Follow the interface** has one scheme for a dark interface and one for a light one. **One scheme** keeps the same always.
  You can adjust the background, the text, the cursor and the selection. **Minimum contrast** makes text readable that a program colours too
  dimly.
- **Palette:** the 16 colours that programs use, and where the other 240 come from.
- **Display:** on a Mac, how far the desktop shows through. On both systems, how much a terminal fades while another pane has the keyboard.
  Here you also choose the **Cursor shape**, a block, a bar or an underline, and if it blinks.
- **Themes:** gives the terminals the colours and the code font of a theme.

**Import…** under **Colours** reads schemes of iTerm2, Windows Terminal, Ghostty and base16.

<!-- topic: terminals.look.host -->
### For one host or one folder

Choose **Details and Settings…** in the menu of a host. It can have its own **Tab colour**, **Terminal colours** and **Font size**. In the
settings of a folder, **Terminal tint** lets the background of all its terminals lean towards the colour of the folder. This helps you see
at a glance that you are in production.

What a host sets counts before its folder, and the folder before **Settings** › **Terminal**.

<!-- topic: terminals.highlighting -->
### Highlight words in the output

Kairo colours errors, warnings, addresses, dates and paths in the output. The rules are in **Settings** › **Terminal** › **Rule sets**.
**Copy to edit** lets you change a set that came with Kairo, and **Restore built-in** brings it back. If two rules match the same text, the
first one wins.

A rule finds text with a regular expression. The preview shows what it does to a sample, or to the last 200 lines of the terminal you used
last. Only the display changes: the log and the text you copy stay as they were. A rule that takes too long is switched off in that
terminal, and a line says so.

Unless you say otherwise, a terminal uses the set `base`. To give a host other sets, write their names into `highlight_sets` for it in the
file `hosts.toml`. The path of the folder with that file is at the end of **Settings** › **Terminal** › **Sessions**.

A rule can also do something when it matches, such as run a macro: see [Triggers](14-macros-and-aliases.md#macros.triggers).

---

## What’s next

- [11-ssh-hosts.md](11-ssh-hosts.md): hosts, passwords, jump hosts and tunnels
- [13-running-commands.md](13-running-commands.md): run a command from a note
- [14-macros-and-aliases.md](14-macros-and-aliases.md): keep the commands you often type
- [16-session-logs.md](16-session-logs.md): read and replay old output
