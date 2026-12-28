---
title: "Code"
description: "Move through source code, follow stack traces, rename a name everywhere, and compare two texts"
order: 8
reviewed: 1.10.0 e9889430
---

<!-- topic: code.overview -->
# Code

Kairo colours source code, lists what is defined in it, and takes you from a name to its definition. It is made for reading code and for
small changes. It does not run or check your programs.

These languages have everything on this page: Python, JavaScript, TypeScript, Rust, Go, Java, C, C++, Ruby, PHP and shell scripts. A file
without an ending counts as one of them if its first line names it, such as `#!/usr/bin/env python3`. Kairo indexes such files only with
**Index files with no extension** on.

> [!NOTE]
> Kairo does not list source code at first. Add the kinds you use, such as `py`, in **Settings** › **Paths & files**. Without that,
> definitions, references and renaming work only in the open file.

Other kinds, such as JSON, YAML, SQL, HTML, CSS, TOML, Kotlin, C# and Swift, are coloured only.

---

<!-- topic: code.navigation -->
## Go from name to name

Put the cursor on a name, or right-click it.

| What you want | Key | In the right-click menu |
| --- | --- | --- |
| Where is it defined? | <kbd data-key="definition">F12</kbd> | **Go to Definition** |
| Where is it used? | <kbd data-key="references">⇧F12</kbd> | **Find All References** |
| Go back to where you were | <kbd data-key="back">⌃-</kbd> | |
| Go forward again | <kbd data-key="forward">⌃⇧-</kbd> | |
| Go to the other bracket | <kbd data-key="bracket">⌘⇧\\</kbd> | |

You can also hold <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>, and click the name.

**A definition** opens at its line. If there are several with that name, you choose from a list. If you are already on the only one, Kairo
shows where the name is used instead.

**References** come in the sidebar, by file. A line with `def` is a definition. Click a line to go there, and press <kbd>Esc</kbd> in the
list to have your files back. The list ends at 2,000 places.

To find a function or class by its name, without a place to start from, see [04-finding-things.md](04-finding-things.md#search.prefixes).

### How far it looks

- Kairo compares names, not meanings. Two functions with the same name in different files both appear.
- Names in comments and strings do not count as references.
- It looks in the indexed files of the same language. JavaScript and TypeScript count as one, and so do C and C++.
- If files of this kind are not in the index, Kairo looks only in the open file. **Find All References** tells you so.
- Definitions in files over 512 KB are found only while you are in that file.

---

<!-- topic: code.rename -->
## Rename a name everywhere

> [!WARNING]
> Rename goes by the name, like the references. If the same name means something else in another file, it changes there too. Look at
> **Find All References** first.

1. Put the cursor on the name and press <kbd data-key="rename">F2</kbd>, or choose **Rename Symbol…** from the right-click menu.
2. Type the new name.
3. Kairo tells you how many places in how many files will change. If files of this kind are not in the index, only the open file changes,
   and Kairo says so. Click **Rename**.

It looks in all your folders, at files of the same language. Comments and strings stay as they are. To choose place by place, use
[Replace](04-finding-things.md#search.replace) with **Match case** and **Match whole word** instead.

- **Files that are not open** are changed on the disk at once.
- **Files open in tabs** are changed there, but not saved: save them.
- **Over 2,000 places,** Kairo refuses.

To take it back, click **Undo** in the message right after. Files on the disk can also be put back later from **Edit** ›
**Replace History…**

---

<!-- topic: code.outline -->
## See what is in a file

<i data-icon="list-tree"></i> **Show symbols** in the toolbar of the document lists its functions, classes and the like. The list follows
the cursor. Click a line to go there.

<i data-icon="panel-right"></i> **Show minimap** draws the whole text in small at the side.

<i data-icon="info"></i> **Show document info** is there for other files too. It has the size, dates, permissions, number of lines and words
and line endings of a text up to 8 MB, and whether the file is in the index. You can copy the path and the checksums, **MD5** and
**SHA-256**. For files over 256 MB there are no checksums.

If you do not see a button, click <i data-icon="ellipsis"></i> **More actions**: in a narrow pane the buttons are behind it.

### Fold parts of the text

<kbd data-key="fold">⌥⌘[</kbd> folds the part at the cursor and <kbd data-key="unfold">⌥⌘]</kbd> opens it. <kbd data-key="foldAll">⌥⌘0</kbd>
and <kbd data-key="unfoldAll">⌥⌘J</kbd> do it for the whole file. You can turn this off with **Code folding** in **Settings** › **General**.

### Type in several places

Hold <kbd>⌥</kbd>, on Linux <kbd>Alt</kbd>, and click to add another cursor. With <kbd>⇧</kbd> too, drag to select a block of columns.

<!-- topic: code.json -->
### JSON

A JSON file has two more buttons. <i data-icon="circle-check"></i> **Validate JSON** turns green for a moment if the text is right. If not,
a bar says where. <i data-icon="braces"></i> **Toggle JSON formatting (pretty ↔ one line)** spreads it over lines or puts it on one. Only
the spaces and line ends change.

---

<!-- topic: code.traces -->
## Follow a stack trace

A program that fails often prints files and line numbers. When such a text is open in Kairo, for example a log, you can go from it to the
code: right-click the path and choose **Open**, which has the file and the line behind it. A click with
<kbd>⌘</kbd>, on Linux with <kbd>Ctrl</kbd>, does the same.

Kairo knows paths such as these:

```text
File "/srv/app/main.py", line 42
at com.example.Orders.load(Orders.java:118)
src/app.ts(12,5)
src/main.rs:20:9
```

The path does not have to exist on your computer. Kairo looks for it beside the open file and in the folders above, then for the indexed
file whose path ends the same way. If several fit, you choose.

If the file is outside your folders, Kairo asks before it opens it.

To send someone a place in a file, right-click the line and choose **Copy Reference**. It copies the path with the number of the line.

---

<!-- topic: code.compare -->
## Compare two texts

**Two files side by side:** show one in each pane, then click <i data-icon="git-compare"></i> **Compare the two files** in the title bar.
With more than two panes it takes the first two that show a file. The button is not there while a terminal is in front.

**Without a second pane:** right-click a tab and open **Compare With**:

- another open file
- **Saved Version**: what you have changed since you last saved
- **Clipboard**: the text you copied

**Two parts of a text:** select the first, right-click and choose **Keep Selection for Compare**. Select the other, here or in another file,
and choose **Compare with Kept Selection**.

### Read the result

The first text is on the left and the second on the right. If you started from the menu of a tab, that tab is on the left. With
**Saved Version** the saved text is there.

What is only on the left is red, and what is only on the right is green. In a changed line the part that differs is marked. The numbers at
the top count the lines added and removed.

You see the texts as they are in Kairo, also what you have not saved. The result cannot be changed there. Long lines are cut at the edge.

If the texts are the same, Kairo says so. In a comparison of more than 3,000 rows, long parts that are equal become one line with their
number. If there are still more, a line at the end says so. The numbers at the top always count all of it. <i data-icon="x"></i> **Close compare**
brings the panes back.

Excel files cannot be compared.

---

## What’s next

- [04-finding-things.md](04-finding-things.md): find text and symbols in all your folders
- [06-logs-and-highlighting.md](06-logs-and-highlighting.md): read the log that the stack trace is in
- [09-tools.md](09-tools.md): look into values, change text, test regular expressions
