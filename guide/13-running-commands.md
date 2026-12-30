---
title: "Running commands"
description: "Run a command from a note, choose where it runs, and use Kairo from other programs"
order: 13
reviewed: 1.14.0 0fb6224f
---

<!-- topic: commands.overview -->
# Running commands

A note often holds the commands for a job. Kairo can run them in a terminal, so that you do not have to copy them. Other programs can do the
same with the `kairo` command.

Nothing runs because you open or read a document. But another program can run a command in a new terminal on this computer without a
question: [When Kairo asks](13-running-commands.md#commands.asking).

---

<!-- topic: commands.notes -->
## Run a command from a note

There are two ways: from the text while you edit, and from the preview.

<!-- topic: commands.notes.editor -->
### From the text

1. Put the cursor on the line, or select several lines.
2. Press <kbd data-key="runInTerminal">⌃⌘↩</kbd>. The **Tools** menu has it too, as **Run Selection in Terminal**, and so has the
   right-click menu.

A new terminal opens beside the document, and the command runs in it. This works in every text you can open in the editor, not only in
Markdown.

- An empty line, or a line that is only a comment with `#`, does not run.
- If the text shows prompts, as `$ df -h`, only the lines with a prompt run, without the `$`. The rest is taken for output.
- More than one line: Kairo shows them and asks. **Always Run** stops this question for good.

<!-- topic: commands.notes.preview -->
### From the preview

In the preview of a Markdown document, a code block has a **▶** when its language is `sh`, `bash`, `zsh`, `shell` or `console`:

````markdown
```sh
df -h
```
````

A click runs the whole block on this computer. For a host, go to the text and use **Run In…** in the **Tools** menu. Kairo always shows the
text and asks first, because the document may come from someone else.

In a `console` block with prompts, only the lines after `$` run. Slides have no such button, and neither has a block that is only indented.

> [!WARNING]
> Read the text in the question before you choose **Run**. A command in a document can do everything that you can do yourself.

---

<!-- topic: commands.where -->
## Choose where it runs

**Run In…** in the **Tools** menu, or **Run In** in the right-click menu, lists the places:

- **New Local Tab**
- A new tab on one of your hosts, which the right-click menu has in their folders. Where two have the same title, the name of the host is
  beside it.
- A terminal that is open in this window

For a host, or for a terminal that is open, Kairo shows the text again and asks. **Cancel** is chosen there, so <kbd>⏎</kbd> alone does not
run it.

Kairo types the text into the terminal and presses Enter for you. In a new tab it waits for the prompt first. It types nothing when:

- no prompt appears in time: 15 seconds on this computer, 60 seconds on a host
- a program such as `vim` fills the terminal
- the terminal waits for a password or another login question

You then see the reason. Text with control characters in it is never run.

<!-- topic: commands.where.settings -->
### The usual place

**Settings** › **Tools** has a part named **Run Selection in Terminal**:

- **Run in:** **This app** is Kairo itself. On a Mac you can choose Terminal, iTerm2, Ghostty, WezTerm or kitty, if they are installed.
  **▶** uses this setting too. **Run In…** always stays in Kairo.
- **Start in:** the folder in which the command starts. **The file’s indexed folder** is the one you added to Kairo.
  **The file’s own folder** is the one the document is in.
- **Open a new tab when a window is open** is for iTerm2 and WezTerm.
- **Ask before running more than one line, showing what will run** brings the question back after **Always Run**.

A document that is not saved starts in your home folder. On a host, the command starts where the login puts you.

On a Mac, the system asks once whether Kairo may control Terminal or iTerm2. If you said no, allow it in **System Settings** ›
**Privacy & Security** › **Automation**.

---

<!-- topic: commands.asking -->
## When Kairo asks

It depends on where the text comes from and where it goes:

- **To a new terminal on this computer:** the **▶** always asks. From the editor, Kairo asks for more than one line. For another program it
  does not ask.
- **To a host,** or to a terminal that is open: Kairo asks each time, from a note and from another program.

For a host, **Don't ask again for** `web1` in the question turns it off:

- This counts for that host only. From then on, notes and other programs can run text there without a question. It goes along when you
  rename the host. It ends when you remove the host, or when **Import…** sends it to another address.
- A question about several lines from a note comes in any case, until you turn that one off.
- To have the question back, open **Details and Settings…** of the host and turn on **Ask before another app runs text here (kairo run)**.

The question names the host as it is called now. If you renamed it, the tab can still have the old name. If the host was removed or
renamed by the time you answer, no new tab opens, and Kairo says that nothing was run.

For a terminal on this computer that is already open, the question cannot be turned off.

> [!WARNING]
> Any program that runs under your user account can use `kairo run`. Leave the question on for hosts where a wrong command does harm.

---

<!-- topic: commands.command-line -->
## From another program

The `kairo` command talks to the Kairo that is running. `kairo list` prints your hosts and open terminals. `kairo run` runs a text in one of
them:

```sh
kairo run --tab new -- make test
kairo run --tab new --host web1 -- systemctl status nginx
```

The first line opens a terminal on this computer. The second opens one on `web1`, and Kairo asks you first. You can use this in a script, in
an editor or in a launcher.

`kairo run` ends when the text has been typed. It does not wait for the command, and does not tell you how the command ended.

[06-command-line.md](appendices/06-command-line.md) has all options, and says how to install the command on a Mac.

---

## What’s next

- [06-command-line.md](appendices/06-command-line.md): every option and exit code of `kairo`
- [14-macros-and-aliases.md](14-macros-and-aliases.md): commands you use again and again
- [10-terminals.md](10-terminals.md): the terminal in which they run
