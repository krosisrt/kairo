---
title: "Logs and highlighting"
description: "Read a log, follow it while it grows, and give colours to what matters"
order: 6
reviewed: 1.14.0 0fb6224f
---

<!-- topic: logs.overview -->
# Logs and highlighting

Kairo opens a log like any other file, and adds a few things: it follows the file as lines arrive, it copes with very large files, and it
colours errors, dates and addresses. The colours are rules that you can change, and they work in every file you open, not only in logs.

This page is about log files on your computer. For the output of your terminals, see
[16-session-logs.md](16-session-logs.md#session-logs.overview).

---

<!-- topic: logs.reading -->
## Read a log

Add the folder that holds your logs, for example `~/logs`, and click a file in the sidebar. Kairo treats a file as a log when its name ends
in `.log` or `.out`, and so the older parts of a log, such as `app.log.1`. It lists only the endings among its
[file types](17-make-it-yours.md#settings.file-types): for the older parts add `1`, and add `out` if you need it.

These help you read:

- <i data-icon="text-wrap"></i> **Enable text wrap** folds long lines, so you see all of them. It is off again when the pane shows another
  file.
- <i data-icon="arrow-right-to-line"></i> **Tab width** sets how wide a tab is in this file, until you close it.
  **Settings** › **General** has the width for all files, and the widths to choose from.
- <i data-icon="panel-right"></i> **Show minimap** draws the whole file as a narrow strip beside the text.
- <kbd data-key="goToLine">⌃G</kbd> goes to a line by its number.
- **Value hints** put a small label after a number that is hard to read, such as the local time after a Unix time. They are off at first:
  [See more in the text itself](09-tools.md#tools.hints).
- **Find** in the sidebar can take only the lines from one level up, or between two times:
  [04-finding-things.md](04-finding-things.md#search.find).

When a program changes a file that you have open, Kairo reads it again. If you have changes that are not saved, a bar asks you first:
[Another program changed the same file](19-when-something-is-wrong.md#help.changed-on-disk).

<!-- topic: logs.large-files -->
### Large files

Kairo shows the first 8 MB of a larger file, and a bar above the text says so. You can read it but not change it, so a save can never cut
the file.

To see the end, follow the file. To look for a word in a file over 10 MB, use the search:
[04-finding-things.md](04-finding-things.md#search.large-files).

---

<!-- topic: logs.follow -->
## Follow a log

Click <i data-icon="logs"></i> **Follow** in the toolbar. New lines appear as they are written, like with `tail -f`: Kairo reads what was
added every second.

For a file that is not a log, right-click in the text and choose **Follow (tail -f)**.

- **At the end of the file** the view moves along with the new lines.
- **When you scroll up** it stays where you are. A button counts the lines that arrive meanwhile. Click it, or scroll down again, to be back
  at the end.
- **When no tab shows the new lines,** the title bar shows **1 log updated**. Click it, and choose the file in the list to go to its end.

While you follow you see every line. To list only the errors, use **Find** with **Level**:
[04-finding-things.md](04-finding-things.md#search.find).

You cannot write in a file while you follow it. If it has changes that are not saved, save or revert them first.

<i data-icon="logs"></i> **Stop following**, or **Stop** in the bar above the text, ends it. You can then write in the file again.

<!-- topic: logs.follow.large -->
### Large and rotated logs

Of a file over 8 MB you see the last 8 MB. The line numbers are those of the whole file. If you follow for a very long time, Kairo drops the
oldest lines from the view. Nothing is removed from the file. After you stop, a large file shows its first 8 MB again.

When a log is emptied, or replaced by a new file with the same name, Kairo starts again with the new content. While there is no file, the
bar says that Kairo is waiting for it. After a few seconds the title bar shows **1 missing**. Kairo keeps looking until you stop following.

---

<!-- topic: logs.highlighting -->
## Highlight what you look for

To mark a word for a moment, without a rule:

1. Select it.
2. Press <kbd data-key="pinHighlight">⌥Space</kbd>, or right-click and choose **Highlight**.

Every place with the same text gets a coloured background. Capital letters count. Do it with another word, and it gets another colour:
useful to follow two request numbers through one log. The same key on the same word takes the colour off.

<i data-icon="eraser"></i> **Clear all on-the-fly highlights** removes them all. These marks belong to the pane: they stay when you show
another file in it. They are gone when you show something else there, such as a terminal, and they are not saved. They work in the preview
of a note too, but not in the drawing of a diagram.

If the key does nothing, look at **On-the-fly highlight** in **Settings** › **Highlighting**. **Change Key…** beside it leads to its key in
**Shortcuts**, where you can choose another: useful if another program on your computer has it.

---

<!-- topic: logs.rules -->
## Rules that colour every file

**Settings** › **Highlighting** has the rules under **Global highlights**. Kairo comes with 18: for the levels of a log, for good and bad
results, dates, IP addresses, web addresses, UUIDs, durations and HTTP errors. All of them are on.

<!-- topic: logs.rules.add -->
### Add a rule

1. Click **+ Add rule**.
2. Give it a **Name**, for example `Request id`.
3. Write the **Pattern**, a regular expression, for example `\breq-\d+\b`.
4. Paste a line of your log in **Test line**. It shows what the rule would colour, and the number of matches.
5. Click the small square to pick a colour.

The rule works at once in every open file. Capital letters do not count. A pattern with a mistake colours nothing, and the page says why.

To test a longer pattern, use the Regex Checker: [09-tools.md](09-tools.md#tools.regex).

<!-- topic: logs.rules.extension -->
### Rules for one kind of file

Under **Per extension**, click **+ Add extension group**, write the extension without the dot, and add rules to it. They colour only files
with that extension.

Where two rules want the same text, a rule for the extension wins over a global one. Between two rules of the same list, the higher one
wins.

<!-- topic: logs.rules.where -->
### Where the rules colour

The rules always colour the text of a file. Above the list you choose two more places:

- **Also in tables**, on at first: CSV files, JSON lists and Excel sheets shown as a table. In an Excel sheet a rule looks at what the cell
  shows, not at its formula.
- **Also in rendered Markdown**, off at first: the preview of a note. Diagrams and slides are never coloured.

There is a limit, so that a very large file stays quick: the first 20 matches in a cell of a table, the first 100,000 characters of a row
shown as a card, and about 20,000 matches in a note.

<!-- topic: logs.rules.off -->
### Turn a rule off

Take away the tick at the start of its line: the rule stays in the list, and you can turn it on again. **×** removes it. Rules that came
with Kairo can be had again: click **+ Bring back the built-in rules you removed**, which is there once you have removed one.

<!-- topic: logs.rules.other -->
### What else has colours

At the top of the page you can turn these on and off:

- **Syntax highlight**: the colours of code, on at first. **Syntax colors…** shows the classic set, and **Recognized formats…** the
  languages.
- **Rainbow CSV**: a colour for each column of a CSV file, on at first.
- **Indent rainbow**: a colour for each step of the indent, off at first.

The rules on this page do not reach the terminals, which have rules of their own: [10-terminals.md](10-terminals.md#terminals.look).

---

## What’s next

- [04-finding-things.md](04-finding-things.md#search.find): find in one file and in many
- [16-session-logs.md](16-session-logs.md#session-logs.overview): the output of your terminals, kept and played again
- [17-make-it-yours.md](17-make-it-yours.md#settings.overview): the other settings
