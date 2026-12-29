---
title: "Session logs"
description: "What Kairo keeps of your terminal sessions, how to read and replay it, how long it stays, and how to turn it off"
order: 16
reviewed: 1.13.0 b0e3096e
---

<!-- topic: session-logs.overview -->
# Session logs

Kairo keeps the output of every terminal session, so you can look up later what a command said. This is on from the start, for ssh and mosh
hosts, local shells and commands. The logs stay on your computer.

---

<!-- topic: session-logs.content -->
## What is in a log

Each session has two files:

- **The text,** for reading. Each line starts with the time in UTC, the common time of the world, not your local time. Colours are left out.
- **The recording,** for the replay. It has everything the screen showed, with its timing.

A program that fills the screen, such as `vim` or `less`, leaves only one line in the text. The recording has all of it.

> [!WARNING]
> Kairo logs what the screen shows, not the keys you press. A password you type at a prompt that hides it is not in the log. A password you
> can see on the screen is, and so is every secret that a command prints. The files are not encrypted. Only your user account can read them.

---

<!-- topic: session-logs.open -->
## Find a session

Press <kbd data-key="sessionLogs" data-in="terminal">⌘⇧L</kbd>, or click **+** at the bottom of the host list, then **Session Logs**. The
panel opens on the right with the sessions of the host you are on, by day, the newest first. Choose another host at the top.

Each line shows when the session started, in your local time, how long it was and how big its files are. A coloured dot marks a session that
is still open. Rest the pointer on a line to see how it ended.

<!-- topic: session-logs.text -->
### Read and search

Click <i data-icon="scroll-text"></i> **Open the text**. The log opens in a tab, for reading only. Search in it as in any other file. For
the terminal in front of you there is a shorter way: right-click in it, then **Open Logs**.

The panel has no search of its own. To look in all logs, use [**Find**](04-finding-things.md#search.find) with **Folder…** and the
[folder of the logs](16-session-logs.md#session-logs.limits).

The text can be a little behind the screen, because a line is written when it is finished. A very long session is split into parts of 50 MB.
**Open the text** opens all of them.

<!-- topic: session-logs.replay -->
### Replay

Click a session, or <i data-icon="play"></i> **Replay**. It plays in a tab, as it looked.

- <kbd>Space</kbd> pauses and goes on. <kbd>←</kbd> and <kbd>→</kbd> go back and forward 5 seconds. You can also drag the timeline.
- The speed goes up to 8 times.
- **Skip pauses** is on: a pause longer than 2 seconds takes 2 seconds.

A replay only shows. It runs nothing.

A recording over 64 MB does not play in Kairo. The message then gives the command to play it with `asciinema`, a separate program. If the
log has several parts, the command names all of them, in their order.

---

<!-- topic: session-logs.limits -->
## How long they stay

Kairo keeps logs for 90 days, and 5 GB in all hosts together. When it starts, and every hour after that, it deletes the files that are too
old, then the oldest ones until the rest fits. The log of a session that is open stays, with all its parts, and does
not count for the 5 GB.

These two limits cannot be changed. To keep a log for longer, copy its files to another folder:
<i data-icon="folder-search"></i> **Reveal in Finder** shows them. On Linux it is called **Reveal in the File Manager**.

The files of one session begin with the same date and time, such as `2027-01-31_091500_web1`. `.log` is the text, `.cast` the recording.
Kairo replays only what is in its own folder. `asciinema play` plays a copy.

The folder of the logs is written at the end of **Settings** › **Terminal** › **Sessions**. It has a folder for each host, and `local` for
local shells.

---

<!-- topic: session-logs.off -->
## Turn it off

- **For every host:** turn off **Log every session** in **Settings** › **Terminal**.
- **For one host:** right-click it, then **Details and Settings…**, and turn off **Log sessions**.

What you set for a host counts more than the setting for all. You can also turn it off for all and on for one host.

This counts for sessions you open afterwards. An open session goes on as it began. The bar at the bottom of a terminal says **logged** with
the name of the file, or **not logged** with the reason.

Logs you already have stay until you delete them or they are too old. One thing is written even with the logs off: the file of
**Connect with Debug…**

---

<!-- topic: session-logs.delete -->
## Delete a log

Click <i data-icon="trash"></i> **Delete** on the line of the session. Kairo asks, then deletes its text, its recording and its debug file.
This cannot be undone. A session that is open cannot be deleted: close its tab first.

There is no button that deletes everything. To do that, close the sessions of the host, show its folder with the button at the top of the
panel, and delete the files there.

---

## What’s next

- [06-logs-and-highlighting.md](06-logs-and-highlighting.md#logs.reading): read a long log
- [11-ssh-hosts.md](11-ssh-hosts.md#hosts.debug): find out why a connection fails
- [12-remote-files.md](12-remote-files.md#remote-files.transfers): the list of transfers
