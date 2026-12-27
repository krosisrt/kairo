---
title: "What’s new"
description: "What changed in each version of Kairo"
order: 20
reviewed: 1.9.1 cfe9e124
---

<!-- topic: whats-new.latest -->
# What’s new

---

<!-- topic: whats-new.1-9-1 -->
## 1.9.1

### New

- **This guide,** in a tab beside your work. <kbd data-key="helpHere">F1</kbd> opens the part about what is in front, and the **Help** menu
  has the rest. In **Settings**, <i data-icon="circle-question-mark"></i> **Help** opens the part about the page you are on.
- **Markdown previews** show footnotes, formulas, links between notes such as `[[other-note]]`, lists of terms, and colours in code. A link
  can go to a heading of another file. [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md) has the details.
- **Linux:** the `.deb` package and the AppImage are on GitHub, beside the Mac's version.
- **The `kairo` command on a Mac:** **Settings** › **General** installs it. [06-command-line.md](appendices/06-command-line.md) says what it
  does.
- **Databases:** the SQL in a tab is there again at the next start, unless it has a password in it.
- **Slides:** the preview shows the speaker notes under each slide.
- **Settings** › **Secrets** lists the names of what is stored.
- **On Linux,** <kbd>Ctrl</kbd> and a click goes to a definition or opens the file of a stack trace, as <kbd>⌘</kbd> and a click does on a
  Mac.

### Do this once

- **If you let Kairo remember the passphrase of a key,** it may have taken the place of the password of that host, and then went to the host
  as its password. In **Settings** › **Secrets**, delete the entry `login-` with the name of the host. Connect again, and remember the
  password when you are asked.
- **If you typed a password in the address of an FTP server,** the folder of its logs may have the password in its name. Delete that folder:
  [16-session-logs.md](16-session-logs.md) says where the logs are.
- **If a macro has a key that you need to type,** such as `Shift+D` or `Ctrl+C`, that key no longer runs it. Give the macro another one.

### Other keys

On Linux only, as in other programs there:

| What it does | Before | Now |
| --- | --- | --- |
| Larger and smaller text | <kbd>Super</kbd> with + and - | <kbd>Ctrl</kbd> with + and - |
| The usual size again | <kbd>Super</kbd> <kbd>0</kbd> | <kbd>Ctrl</kbd> <kbd>0</kbd> |
| Back and Forward | <kbd>Ctrl</kbd> with - and with <kbd>Shift</kbd> - | <kbd>Alt</kbd> with ← and → |

### Your data is safer

- **Upload with Replace** keeps the old file on the host until the new one is there in full. Before, **Stop** or a lost connection could cost
  you both. Many small files take longer to upload for this reason. [12-remote-files.md](12-remote-files.md#remote-files.upload) has the
  exceptions.
- **Upload…** asks when a name is taken, as a drop does. When the host does not answer that question, nothing is written.
- **Delete…**, **Rename…** and **New Folder…** in the files of a host act in the folder that the question names, also when the panel has
  followed the terminal elsewhere.
- **A database tab** asks before it closes with a change that waits for **Commit**.
- **Quit** asks while a transfer runs.
- **Formatting JSON** changes only the spaces. Before, it changed long numbers and lost a key that was there twice. Converting keeps long
  numbers too.
- **Replace All** with several words warns you that each word is replaced by itself.
- **The log of a long session** keeps its earlier parts while the session is open.

### Your secrets are safer

- A password in the address of an FTP server is taken out before the address is shown or kept.
- **Record Macro** no longer keeps a secret that you paste at a question such as `Token:`. The macro asks for it.
- `{{clipboard}}` in a macro asks before it types several lines, as a paste does.
- A trigger runs only a macro that is meant for the terminal it is in.
- The question of `kairo run` goes away when the program that asked is gone. A folder that is not there is an error.
- The text of files such as `prod.env` is no longer in the search.

### Fixed

- In a preview, the lines at the top of a note (front matter) are left out, keys look like keys, and small headings are not smaller than the
  text.
- Wide pictures and long names stay inside the page. Lists, tables and code have space around them.
- Diagrams are drawn in lists and quotes too.
- Links to a heading go there when its name has a sign such as `&`, or is used twice.
- A picture or a link with a stray `%` in its name no longer stops the whole preview.
- With no room for another pane, the preview opens in the same one.
- A file over 10 MB that is not a log is found by the words at its end, as logs were. The search says when it left large files out.
- Files such as `app.log.1` and `app.out` are logs everywhere, also for following.
- A highlight rule of Kairo's that you remove stays away, and you can bring it back.
- A second new document on the same day gets a name of its own.
- A slow pattern in the Regex Tester no longer stops the window. The Regex Checker is closer to the real `grep` and Go.
- Compare counts the changes of the whole texts, and says when they are the same.
- Definitions, references and **Rename** find scripts without an ending. **Rename** says when it changed only the open file.
- `kairo list` shows the terminals of all windows.
- No line is written about a transfer when **Log sessions** is off for the host.
- On Linux, some texts named a key of the Mac, and <kbd>F2</kbd> did not edit the cell of a table.

---

<!-- topic: whats-new.1-9-0 -->
## 1.9.0

Kairo and Skein are one app now. Files and terminals are tabs of the same window. If you used Skein, read
[18-coming-from-skein.md](18-coming-from-skein.md) first.

On a Mac you need macOS 13 or later. For 1.3.0, macOS 11 was enough.

### New

- **The sidebar has three views:** Hosts, Files and Find. Your folders, tabs and settings are as you left them.
- **Terminals** on this computer and on your SSH hosts, with [tunnels](11-ssh-hosts.md#hosts.tunnels), macros and the files of a host over
  SFTP and FTP.
- **Databases:** SQLite and PostgreSQL. A SQLite file in your folders opens in a tab, and is only read until you choose **Unlock…**
- **Commands in a note** run in a terminal tab beside it, on this computer or on a host. If you had chosen another terminal, such as iTerm2,
  it stays. If you want Apple's Terminal, choose it again in **Settings** › **Tools**.
- **Session logs:** the output of every session is kept for 90 days, 5 GB at most. [16-session-logs.md](16-session-logs.md) says what is in
  them and how to turn them off.
- **Terminal tabs come back** at the next start. Each connects when you first show it.

### Moved

- New document, **Add Folder…**, **Refresh Index** and **Index Usage…** are at the bottom of the sidebar.
- Compare is in the title bar only when there are two files to compare.

### Other keys

| What it does | Mac | Linux |
| --- | --- | --- |
| Go to a tab | <kbd>⌘</kbd> and 1 to 9 | <kbd>Alt</kbd> and 1 to 9 |
| Go to a pane | <kbd>⌃⌘</kbd> and 1 to 4 | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Alt</kbd> and 1 to 4 |
| New terminal | <kbd>⌘</kbd> <kbd>T</kbd> | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>T</kbd> |
| Go to symbol in workspace | <kbd>⌥⌘</kbd> <kbd>T</kbd> | <kbd>Ctrl</kbd> <kbd>T</kbd>, as before |
| Reopen a closed tab | <kbd>⌘⇧</kbd> <kbd>T</kbd>, as before | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Y</kbd> |

[01-shortcuts.md](appendices/01-shortcuts.md) lists every key.

### Safer

- **The run button of a note** shows the whole command first. Before, a note could hide a part of what the button ran.
- **A preview** is sealed off from the rest of Kairo: one more barrier against scripts in a document.
- **Very large or damaged Excel files** no longer use up the memory. Of a very large sheet you see the first part.
- **A saved password** answers only its own host. A jump host that wants a password asks you for it.
- **FTP:** files always come from the server you connected to. A server that sends them from another address no longer works.
- **The history of a database** no longer keeps a statement that has a login in an address.

### Fixed

- In a comparison, a changed line no longer has gaps around the changed words.
- An alias typed right after a macro is replaced again.
- On Linux, a window with many terminals no longer hangs.

### If you go back to 1.3.0

- Your files, document tabs and settings are still there. Terminal and database tabs are closed, and the keys you changed do not count.
- Commands may run in Apple's Terminal again, until you choose another one in its settings.
- Your hosts and what belongs to them are kept, and are there again when you return.
