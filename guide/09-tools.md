---
title: "Tools"
description: "Look into a value, change or convert text, generate passwords, and test regular expressions"
order: 9
reviewed: 1.14.0 0fb6224f
---

<!-- topic: tools.overview -->
# Tools

A log has a time as a long number, a note has a token, a file has JSON on one line. The tools read such values, change them, or make new
ones, without a website: the text stays on your computer.

They work in the text of a document, not in a preview. There are four ways to open one:

- <kbd data-key="tools">⌘⇧P</kbd>, or <i data-icon="wrench"></i> **Tools** in the toolbar of the document. The search field opens and lists
  the tools that fit what you have selected or where the cursor is. Type to find one by name.
- **The right-click menu** of the text.
- **The menu Tools,** with the most common ones.
- **A button of your own:** choose up to 12 tools under **Toolbar buttons** in **Settings** › **Tools**.

**What a tool works on:** the selection. If nothing is selected, the tools for lines, for formatting JSON and for converting files take the
whole document, and the others take the value at the cursor.

---

<!-- topic: tools.inspect -->
## Look into a value

Put the cursor on a value, or select it, and press <kbd data-key="inspect">⌘I</kbd>. <kbd>⌥⌘</kbd> and a click do
the same, on Linux <kbd>Ctrl</kbd> <kbd>Alt</kbd> and a click. A small card opens. Click a line of it to copy that line.

| Value | Some of what the card shows |
| --- | --- |
| Date, or Unix time such as `1767225600` | The same moment in other forms |
| JSON Web Token | What is in it, and whether it has expired. The signature is not checked |
| URL, or URL-encoded text | Its parts, or the plain text. A password in it is shown as dots, and a click on that line copies it |
| IPv4 or IPv6 address, or a range | Private, public or other. For an IPv4 range, its first and last address |
| UUID, hex digest, Base64 | The version of the UUID, the likely kind of digest, the decoded text |
| Colour | The colour, its other notations, and its contrast on white and black |
| Number | The same in hexadecimal and binary, and read as a size or a duration |
| Cron schedule | The next times it runs |
| Invisible characters | Which ones are in the selection |

If a value can be read in more than one way, the others stand after **Also:**. Buttons at the bottom replace the value in the text with
another form of it.

A cron line is recognised at the cursor only in files with `cron` in their name. Elsewhere, select the schedule first.

---

<!-- topic: tools.transform -->
## Change text where it is

Right-click and choose **Transform**:

| Group | What it does |
| --- | --- |
| **Encode** | Base64, URL and HTML, in both directions |
| **JSON** | Check, spread over lines, put on one line, sort the keys, turn text into a JSON string and back |
| **Time** | Unix time to a date and back |
| **Case** | `camelCase`, `snake_case`, `kebab-case`, capitals and others |
| **Lines** | Sort, reverse, shuffle, remove duplicate or empty lines, spaces at the end, invisible characters |
| **Hash** | MD5, SHA-1, SHA-256, SHA-384 and SHA-512, on a card |

The result takes the place of the text, except for **Hash** and the JSON check. A message offers **Undo**. If the document has more values
of the same kind, it also offers **Do All** with their number.

In a document that you cannot change, the menu is **Transform and Copy**, and the result goes to the clipboard.

---

<!-- topic: tools.convert -->
## Convert into a new document

**Convert to New Tab** in the right-click menu leaves the text alone and opens the result beside it, not saved yet:

- **JSON → YAML**, **YAML → JSON**, **CSV → JSON**, **JSON → CSV** and **CSV → Markdown Table**.
- **JWT → New Tab** and **Base64 → New Tab**: the decoded content.
- **Extract** lists all values of one kind in the text, such as URLs, IP or email addresses, UUIDs or dates. Each is there once, with how
  often it comes and the line of the first one. The most frequent is on top.
- **JSON Path…** takes values out of JSON. For example, `$.items[*].id` gives the `id` of every item. Conditions, such as only the items
  over a price, are not supported.

What is made from JSON, YAML or CSV keeps all digits of long numbers. If a JSON object has the same key twice, the last value counts, and
the message says so.

---

<!-- topic: tools.generate -->
## Generate passwords and ids

**Tools** › **Generate…** opens a card with five tabs:

| Tab | What you choose |
| --- | --- |
| **Password** | 8 to 64 characters, and which kinds |
| **Passphrase** | 3 to 12 words from a list of 7,776, what stands between them, a capital, a digit |
| **Token** | 8 to 128 random bytes, as **Hex**, **Base64** or **Base64url** |
| **UUID** | **v4 (random)** or **v7 (time-ordered)** |
| **Now** | The current time in one of five forms |

**↻ New** makes another one, **Copy** copies it, **Insert** puts it at the cursor. For the first three, a bar shows how strong it is.

**No look-alikes** leaves out characters such as `l`, `1` and `O`. **Shell-safe** uses only symbols that need no quotes in a shell, and
comes on by itself in a `.env` file or a shell script. It then stays on until you turn it off.

Kairo remembers your choices, not what it made.

**Insert UUID** and **Insert Current Time** in the menu **Tools** need no card. The time is in UTC, the common time of the world, not your
local time.

---

<!-- topic: tools.hints -->
## See more in the text itself

- **Value hints** put a small label after a value: the local time after a Unix time, `1.84 s` after `1840ms`, a readable size after a number
  of bytes. The label is not part of the text: it is not copied, searched or saved. Turn them on in **Settings** › **Tools**, under
  **In the text**: **In log files** or **Everywhere**. They are off at first.
- **Show Invisible Characters** in the menu **Tools** marks spaces, tabs, line endings, and characters you cannot see at all, such as
  zero-width spaces. The same item hides them again. **Settings** › **Tools** has it too, beside the hints.

---

<!-- topic: tools.regex -->
## Test a regular expression

The same pattern can match in Python and fail in `grep`. The Regex Checker runs one pattern with several engines and shows where they
differ. You need a text in front to open it.

1. If the pattern is in your text, select it.
2. Choose **Tools** › **Regex Checker…** A tab opens beside the document.
3. Write or correct the **Pattern**. The results follow while you type.
4. Under **Flavours**, click the languages and programs that matter to you. Kairo remembers them. A flavour is one way to read patterns,
   such as that of Python.

There are four flavours of `grep`: with and without `-E`, on Linux and on a Mac.

> [!WARNING]
> The `grep` of the system you are not on has the mark ≈: it behaves almost the same as the real one. The Mac's `sed` takes less than its
> `grep`: [the appendix](appendices/05-regex-engines.md) says what. Try an important pattern in the program itself.

The buttons `i`, `m`, `s`, `x` and `u` after the pattern are its flags. Point at one to read what it does. `m`, where `^` and `$` match at
every line, is on at first.

### What it is tested on

**Test on** follows the document you use: go to another tab, and the pattern runs on that one. Click it to stay with one document, or choose
**Typed Text** to write a sample. You can also drop a file on the tab. Of a long text it takes the first 2 MB.

### The five views

- **Results:** the matches of each engine, with their groups. Click one to see it in the document. If an engine refuses the pattern, you
  read its own message.
- **Differences:** one line for each match, and which engines have it.
- **Explain:** the pattern piece by piece, in words.
- **Replace:** write the replacement once, as in JavaScript: `$1` or `$<name>` for a group, `$&` for the whole match. You see how each
  flavour writes it and what it would change. Your document is not changed.
- **Copy as Code:** the pattern ready for Python, Java, Go, PHP, `grep` and others.

If an engine needs too long, Kairo stops waiting and says so. The results of the others are there meanwhile. Kairo does not keep the pattern
when you close the tab or quit: copy one that you want to keep.

[05-regex-engines.md](appendices/05-regex-engines.md) says what each engine is and what it accepts.

### A quick test

**Regex Tester…**, under **Convert to New Tab** in the right-click menu, is a small card for JavaScript only. It lists the matches in the
selection or the document, and stops waiting after one second. **Check in All Flavours** takes the pattern to the Regex Checker.

A very slow JavaScript pattern goes on in the background, here and in the Regex Checker. While two of them are at work, Kairo begins
no other and says so. Wait until one ends, or quit Kairo and open it again.

---

## What’s next

- [13-running-commands.md](13-running-commands.md): **Run Selection in Terminal**, also in the menu **Tools**
- [04-finding-things.md](04-finding-things.md#search.replace): replace text in many files with a pattern
- [07-tables.md](07-tables.md): read CSV and JSON as a table
