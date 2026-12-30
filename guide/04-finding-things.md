---
title: "Finding things"
description: "The search field and its prefixes, Find in many files, and replacing with a way back"
order: 4
reviewed: 1.14.0 0fb6224f
---

<!-- topic: search.overview -->
# Finding things

There are two places to search. The **search field** at the top finds anything by a few letters: files, hosts, commands, and text in your
folders. **Find** in the sidebar looks for text with more conditions, lists every match, and can replace it.

---

<!-- topic: search.field -->
## The search field

<kbd data-key="searchField">⌘K</kbd> takes you there. Before you type, it lists the open documents and sessions, and the hosts you connected
to last.

As you type, the list shows what has a matching name:

- **Files** and **Folders** of your indexed folders
- **Hosts**, by their name, address or folder, and **Open sessions**
- **Symbols**, such as functions and classes in your code
- **Commands** of Kairo

At the same time the sidebar lists the files whose text matches, up to 200.

<!-- topic: search.field.keys -->
### What the keys do

| Key | What it does |
| --- | --- |
| <kbd>↑</kbd> <kbd>↓</kbd> | Choose a line of the list |
| <kbd>⏎</kbd> | Opens the line you chose |
| <kbd>⌘⏎</kbd>, on Linux <kbd>Ctrl+⏎</kbd> | Closes the list and goes to the results in the sidebar |
| <kbd>⇧⏎</kbd> | Takes the words to **Find** |
| <kbd>Esc</kbd> | Closes the list, then empties the field, then leaves it |

If you press <kbd>⏎</kbd> without a choice, Kairo opens the file or connects to the host with exactly that name. If there is none, or more
than one file has it, Kairo opens the first place where the text is.

**With a host chosen,** <kbd>⏎</kbd> connects in a new tab. <kbd>⌘⏎</kbd> connects in a pane on the right and <kbd>⇧⌘⏎</kbd> in a pane
below. On Linux these are <kbd>Ctrl+⏎</kbd> and <kbd>Ctrl+Shift+⏎</kbd>.

**A host that is not in your list** can be typed as an address, such as `ben@192.0.2.10:2222`. An address that begins with `ftp://` or
`ftps://` opens the files of that server.

<!-- topic: search.prefixes -->
### Search for one kind of thing

Begin with one of these signs:

| Sign | Finds | Key that types it |
| --- | --- | --- |
| `>` | A command, or a tool for the open document | <kbd data-key="tools">⌘⇧P</kbd> |
| `@` | A symbol in the open file | <kbd data-key="symbolsInFile">⌘⇧O</kbd> |
| `#` | A symbol in all indexed code | <kbd data-key="symbolsInWorkspace">⌥⌘T</kbd> |
| `:` | A line, as `120`, or a line and column, as `120:8` | <kbd data-key="goToLine">⌃G</kbd> |

To search for text that begins with such a sign, choose **Search contents for** at the end of the list.

[02-commands.md](appendices/02-commands.md) lists the commands.

<!-- topic: search.labels -->
### Search files with a label

Type `label:` and the list shows your [labels](03-the-window.md#window.labels). Go on typing to narrow it, then press <kbd>⏎</kbd> to take
the first, or choose one.

| You type | You get |
| --- | --- |
| `label:runbook` | All files with the label **Runbook**, the newest first |
| `label:runbook disk full` | Those that have both words |
| `label:runbook label:urgent` | Those with both labels |
| `label:"to read"` | A label with a space in its name |

This works in **Find** too, where you also need a word to look for. With **Use regular expression** on, `label:` is text like any other.
If no label has the name you type, a message says so. To look for the text itself, put quotes around it: `"label:runbook"`.

---

<!-- topic: search.rules -->
## How words match

The search field and **Find** follow the same rules:

- **Several words** must all be in the file, in any order. In a file over 10 MB they must be on the same line.
- **Quotes** keep words together: `"connection refused"`.
- **A part of a word** is enough: `erial` finds `serial`. One or two letters match only at the start of a word.
- **Capitals** make no difference.

The buttons in the field change this:

- **Match case** makes capitals count.
- **Match whole word** no longer finds parts of words.
- **Use regular expression** reads everything you typed as one regular expression, a pattern such as `error [0-9]+`. You can test one in the
  [Regex Checker](09-tools.md#tools.regex).
- **Search file names only** leaves the text of the files alone. The key is <kbd data-key="toggleNames">⌥⌘N</kbd>.

<!-- topic: search.large-files -->
### Large files

The text of a file over 10 MB is not in the index. The search field and **Find** read the last 20 MB of the file itself. To read all of it,
use **Find** in **Indexed folders** with **Whole files** on.

The search field reads 256 MB of large files at most, the newest first. When it leaves some out, or reads less of them, a
line above the results says how many.

---

<!-- topic: search.one-file -->
## Find and replace in one file

1. Press <kbd data-key="find">⌘F</kbd> in the file, and type.
2. <kbd>⏎</kbd> goes to the next match, <kbd>⇧⏎</kbd> to the one before. <kbd>Esc</kbd> closes the field.
3. To replace, press <kbd data-key="findReplace">⌥⌘F</kbd> and type the new text. **Replace** changes the match you are at, **Replace All**
   every one in the file.

Undo takes it back. The buttons for capitals and whole words are the same as in the search field. To look only in a part, select it, then
click **Find in selection**.

---

<!-- topic: search.find -->
## Find in many files

<kbd data-key="findInFiles">⌘⇧F</kbd> opens **Find** in the sidebar. Type what you look for. The matches are listed by file, and a click on
one opens it at that line.

**Choose where to look:**

- **Open files** are the documents open in this window, with the changes you have not saved.
- **Indexed folders** are all your folders.
- **Folder…** is any folder on the disk. It is searched directly and not added to the index, and large files are read whole. Here, unlike in
  the index, Kairo at first leaves out what a `.gitignore` lists. It also leaves out hidden files, and files over 500 MB. You can change all
  three.

**Say which files:** `*.yml, deploy/**` in the first field takes only these. The second field leaves files out. Separate patterns with
commas.

**Narrow it down:**

- **In** finds text only in code, in comments and text, or in strings. It works for the languages Kairo knows.
- **Level** takes only log lines of that level or above: **Error**, **Warn+**, **Info+** or **Debug+**. **From** and **To** take only log
  entries between two times.
- **Context** shows up to five lines around each match.

You need a word to look for. To see all lines with errors of one log, open it, choose **Open files** and **Level** › **Error**, and look for
something that every line has, such as the year.

At most 500 matches in a file are listed, and 20,000 in all.

<!-- topic: search.find.results -->
### What you can do with the matches

- <i data-icon="file-text"></i> **Open as a report (Markdown)** puts them in a document.
- <i data-icon="ellipsis"></i> **More** has **Save as CSV…** and **Save as JSON…**.
- <i data-icon="pencil"></i> **Edit lines in the results, then write them back** does what it says: change the lines in the list, then click
  **Write**.

---

<!-- topic: search.replace -->
## Replace

1. In **Find**, click the arrow to the left of the search text. A second field opens.
2. Type the new text. Each match now shows the old and the new text.
3. Capitals make no difference, and parts of words match too: `timeout` also changes `TIMEOUT` and `timeout_ms`. If you do not want that,
   turn on **Match case** and **Match whole word**.
4. Clear the box of any match or file that you want to leave alone.
5. Click <i data-icon="replace-all"></i> **Replace All**. Kairo says how many matches in how many files it will change, and whether each of
   several words is replaced by itself. Nothing happens before you agree.

> [!WARNING]
> If you look for several words, each of them is replaced by the whole new text, wherever it stands. To replace them as one, put quotes
> around them: `"old name"`.

**Preserve case** gives the new text the capitals of the old one.

What happens to the files:

- **Open in a tab:** the text is changed there and not saved, so that you can look at it first.
- **Not open:** the file is written to the disk.
- **More matches than the list shows:** **Replace All** changes those too. To leave them alone, clear the box of the file.
- **Never changed:** files over 8 MB, Excel files, and files that are not in UTF-8, the usual encoding of text. Kairo says how many it
  leaves out.
- **In a folder that is not indexed:** Kairo first asks whether it may change files there, and remembers **Allow**.

<!-- topic: search.replace.patterns -->
### With a regular expression

When **Use regular expression** is on, the new text can hold more than letters:

| Write | To get |
| --- | --- |
| `$1`, `${name}` | What a group of the expression found |
| `$0` | The whole match |
| `\n`, `\t` | A new line, a tab |
| `\U…\E`, `\L…\E` | Capitals, small letters |
| `\#` | A number that counts up from 1 |

**Recipes…**, behind <i data-icon="ellipsis"></i> **More**, keeps a list of such steps under a name and runs them one after the other.
In a step, `label:` is plain text: it does not narrow the files.

<!-- topic: search.replace.undo -->
### Undo a replacement

Right after **Replace All**, click **Undo** in the message.

Later, choose **Edit** › **Replace History…** and pick the replacement. Kairo keeps the originals of files on the disk for seven days, up to
200 MB in all. A file that has changed since is left as it is.

A file that was open in a tab is not among them, because Kairo changed the text in the tab. There, Undo takes the change back until you
close the tab.

---

## What’s next

- [03-the-window.md](03-the-window.md): where files open, and panes
- [11-ssh-hosts.md](11-ssh-hosts.md): the hosts that the search field finds
- [02-commands.md](appendices/02-commands.md): every command of the search field
