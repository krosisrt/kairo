---
title: "The kairo command"
description: "Every subcommand, option and exit code of the command line"
order: 106
reviewed: 1.14.0 0fb6224f
---

<!-- topic: reference.command-line -->
# The kairo command

The program of the app is also a command. With it, a script or another program can see your hosts and open terminals, and run text in them.
[13-running-commands.md](../13-running-commands.md) says what it is good for.

| Command | What it does |
| --- | --- |
| `kairo list` | Prints the hosts and the open terminals |
| `kairo run` | Runs a text in a terminal |
| `kairo --new-window` | Opens a new window. Starts Kairo if it is not running |
| `kairo --version`, `-V` | Prints the version |
| `kairo --help`, `-h` | Prints a short help |

`kairo list` and `kairo run` need a Kairo that is running. They do not start it.

---

<!-- topic: reference.command-line.where -->
## Where the command is

<!-- topic: reference.command-line.mac os=mac -->
### On a Mac

Open **Settings** › **General** and click **Install** under **Command line**. Kairo writes the command to `/usr/local/bin/kairo`, where
every shell looks. macOS may ask for the password of an administrator.

- **Remove,** in the same place, takes it away.
- **If you move Kairo to another folder,** click **Install again** there.
- **If another program has a `kairo` there already,** Kairo leaves it as it is.

<!-- topic: reference.command-line.linux os=linux -->
### On Linux

The package installs the command as `/usr/bin/kairo`. If the name `skein` is free, it leads to the same command, for programs that still use
it.

---

<!-- topic: reference.command-line.files -->
## Open files

```sh
kairo server.log notes.md
```

This opens the files in Kairo, for reading only. If Kairo is not running, it starts. A file that has the name of a subcommand needs a path:
`kairo ./list`.

---

<!-- topic: reference.command-line.list -->
## kairo list

Prints one line of JSON. Here it is with line breaks:

```json
{
  "version": "1.14.0",
  "api": 1,
  "hosts": [
    { "alias": "web1", "group": "Production", "label": "web1", "id": "…", "kind": "ssh" }
  ],
  "tabs": [
    { "id": "3", "title": "web1", "host": "web1" },
    { "id": "4", "title": "zsh", "host": null }
  ]
}
```

- `hosts` are the hosts of your list. `alias` is the name for `--host`.
- `tabs` are the connected terminals of all windows. `id` is the value for `--tab`. For a shell on this computer, `host` is `null`.
- `api` changes only when the form of the answer changes in a way that breaks programs. `version` is
  that of Kairo.

---

<!-- topic: reference.command-line.run -->
## kairo run

```text
kairo run --tab new|<id> [--host <alias>] [--cwd <dir>] [--no-enter] -- <text>
```

| Option | What it does |
| --- | --- |
| `--tab new` | Opens a new terminal |
| `--tab <id>` | Uses an open one, with its `id` from `kairo list` |
| `--host <alias>` | The host of the new terminal. Without it, the terminal is a shell on this computer. Only with `--tab new` |
| `--cwd <dir>` | The folder to run in. A new shell on this computer starts there, and a relative folder is looked for from where you are. Elsewhere Kairo types a `cd` before the text |
| `--no-enter` | Types the text and does not press Enter |
| `--` | Everything after it is the text |

`--tab` and the text are required. The words after `--` are joined with spaces. To send several lines, put them in quotes as one word. The
text must not contain control characters.

If a new shell on this computer is to start in a folder that does not exist, nothing runs and the exit code is 1.

```sh
kairo run --tab new --cwd ~/project -- make test
kairo run --tab new --host web1 -- df -h
kairo run --tab 3 --no-enter -- sudo systemctl restart nginx
```

<!-- topic: reference.command-line.asks -->
### What asks first

In a new terminal on this computer, Kairo runs the text without a question. For a host, and for a terminal that is open, it asks. You can
turn the question off for one host: [When Kairo asks](../13-running-commands.md#commands.asking).

The question shows the whole text, with the `cd` if there is one. Kairo comes to the front for every `kairo run`.

<!-- topic: reference.command-line.wait -->
### When it ends

`kairo run` waits until you have answered and the text has been typed, ten minutes at most. After that it ends with 1, and the question goes
away. The question also goes when you stop `kairo run`. It does not wait for the command to end, and does not return its output or its exit
code.

In a new terminal, Kairo waits for the prompt before it types. If no prompt comes, a program fills the terminal, or a login question is
open, nothing is typed and the exit code is 1. The same happens if the host after `--host` was removed or renamed by the time you answer: the
message is then `web1 is not the same host any more`.

---

<!-- topic: reference.command-line.exit-codes -->
## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done. For `kairo run`: the text was typed |
| 1 | It failed. The message says why |
| 2 | You refused in Kairo |
| 3 | Kairo is not running |
| 4 | There is no such host or open terminal, or the host has no terminal, as a database |
| 64 | The command line was not understood |

Messages go to the standard error output, the answer of `kairo list` to the standard output.

---

## What’s next

- [13-running-commands.md](../13-running-commands.md): when to use the command, and what Kairo asks
- [10-terminals.md](../10-terminals.md): the terminals it uses
