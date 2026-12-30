---
title: "Macros, aliases and secrets"
description: "Keep the commands you often type, record them, send passwords from the keychain, and act on output"
order: 14
reviewed: 1.14.0 0fb6224f
---

<!-- topic: macros.overview -->
# Macros, aliases and secrets

A **macro** types something into a terminal for you: one command, or several steps that wait for each other. An **alias** is a short word
that becomes a longer command when you press Enter. Both live in Kairo and work in its terminals on every host. Nothing is installed there.

The **Library** holds them, together with the [saved queries](15-databases.md#databases.queries) of your databases.

---

<!-- topic: macros.run -->
## Run a macro

Kairo comes with macros for common jobs, such as `disk`, `compose-logs` and `failed-units`. There are several ways to run one:

- **The Library:** <kbd data-key="macroList" data-in="terminal">⌘⇧S</kbd> opens it beside the terminal. It shows the macros for this
  terminal first. A click runs one. The others are folded below, and do not run here. **Macros**, **Queries** and **Aliases** at the top
  show only one kind, and the field finds a macro by its name, its description, its keys, its hosts or what it types. The list is hidden
  while no pane shows a terminal or a database, and comes back with them. You can still open it beside a document.
- **The macro bar:** <i data-icon="zap"></i> **Macro bar** in the title bar shows a row of buttons under every terminal. You choose which
  macros are on it. At first there are none. <i data-icon="library"></i> **Library** at its right end opens the Library.
- **The search field:** type the name of the macro and choose **Run macro**.
- **A key** that you give the macro.

To change a command before it runs, hold <kbd>⌥</kbd>, on Linux <kbd>Alt</kbd>, and click the macro in the Library, or click
<i data-icon="keyboard"></i> **Type it without Enter** on its line. Kairo types it without the last Enter. If the macro has several lines,
those before the last one run at once. This works for macros that only send text and no secret.

One macro runs in a terminal at a time. While it runs, **Stop** is under the terminal. If a macro ends early, the reason is there too.

---

<!-- topic: macros.make -->
## Make a macro

<!-- topic: macros.make.record -->
### Record it

1. Right-click in the terminal and choose **Record Macro…**
2. Type your commands. The bar under the terminal counts the lines.
3. Click **Stop**. The macro opens in **Settings** › **Library**.
4. Read it, give it a name, and click **Save**. Nothing is kept before that.

Kairo records each command as the screen shows it, and waits for the prompt before the next one. A line that is not shown while you type,
such as a password, is not recorded. The macro asks for it instead. What you do in a program that fills the terminal is not recorded either.

> [!WARNING]
> Read the steps before you save: what the terminal showed is in them, also a secret if the program printed it.

You can also select commands in a terminal, right-click and choose **Save Selection as Macro…**

<!-- topic: macros.make.write -->
### Write it

**New macro** in **Settings** › **Library** starts an empty one. A macro has one or more steps:

| Step | What it does |
| --- | --- |
| **Send** | Types a text. End it with `\r` to press Enter |
| **Wait for** | Waits until the output matches a regular expression, 10 seconds if you set nothing else, 600 at most |
| **Pause** | Waits up to 60 seconds |

If the output of a **Wait for** does not come in time, the macro stops there.

In a **Send** step you can use:

| Write | To get |
| --- | --- |
| `\r`, `\t`, `\e` | Enter, Tab, Escape |
| `\\` | One backslash. Write `printf 'a\\n'` for `printf 'a\n'` |
| `\x03` | Ctrl+C. Other control keys work the same way, with their code |
| `{{host}}`, `{{user}}` | The host and the user of this terminal |
| `{{date}}` | Today, as `2027-01-31` |
| `{{clipboard}}` | What is in the clipboard. If it has several lines, Kairo asks first, as with a paste |
| `{{ask:Service}}` | What you type when the macro asks for “Service”, at the moment it comes to that step. Cancel stops the macro |
| ``{{ask:Service:`nginx`}}`` | The same, with a default: leave the field empty and the macro types `nginx` |
| `{{secret:name}}` | A [secret](14-macros-and-aliases.md#macros.secrets) |

An example that follows the log of a service you name:

```text
journalctl -fu {{ask:Service}}\r
```

With a default between backticks, <kbd>⏎</kbd> alone is enough for the usual answer. A macro can ask for more than one value:

```text
journalctl -u {{ask:Service:`nginx`}} --since "{{ask:Since:`1 hour ago`}}"\r
grep -E '{{ask:Pattern:`[0-9]+: (error|fail)`}}' {{ask:File:`/var/log/syslog`}}\r
```

- The field shows the default in grey. What you type takes its place.
- The default is typed exactly as it stands between the backticks: `\d` stays `\d`, and `\r` in it is not <kbd>⏎</kbd>. Quotes, colons and
  braces need nothing in front of them.
- It has to be on one line, and ends at the first backtick with `}}` right after it.
- Without the backticks there is no default: `{{ask:From 10:30}}` asks for “From 10:30”.

**Run on the current tab** tries the macro as it stands, saved or not, in the terminal of the window you used last.

<!-- topic: macros.where -->
### Say where it is for

- **Folders** and **Hosts** limit a macro to these hosts. Separate names with commas. `*` stands for any letters, as in `web*`. If both are
  empty, the macro is for all hosts. If both are filled, one of them has to fit.
- **Runs in** limits it to ssh sessions or to shells on this computer.

<!-- topic: macros.keys -->
### Give it a key

Click the button beside **Keys** and press the keys. They need <kbd>Ctrl</kbd>, <kbd>Alt</kbd>, <kbd>Shift</kbd> or, on a Mac, <kbd>⌘</kbd>.
Kairo refuses keys it uses itself in a terminal, and those of a saved query. The key works while the terminal has the keyboard. If two
macros have the same key and both are for this host, the first in the list runs.

Kairo also refuses <kbd>Shift</kbd> alone with a letter, and keys that the shell needs, such as `Ctrl+C`.

**Show on the bar under the terminal** puts the macro on the macro bar.

<!-- topic: macros.look -->
### Give it a look

- **Description** is a line that the Library shows under the name.
- **Look** gives the macro an icon and a colour. Search the icons, or take one of those that are offered.
- **Bar shows** says what the buttons on the bars have: **Icon and label**, **Icon only** or **Label only**. It counts for all macros and
  saved queries. One without an icon shows its name.

<!-- topic: macros.share -->
### Give it to someone

**Export…** writes the macro to a file, with its look, its keys and the hosts it is for, and **Import…** reads one. A secret is not in the
file, only its name: the other person stores one of their own under the same name. Both work for a saved query too.

If you deleted one of the macros that came with Kairo, **Restore starter macros** brings it back.

---

<!-- topic: macros.secrets -->
## Secrets

A secret is a password that Kairo keeps in the keychain of your system and types for you. No file of Kairo holds it.

1. Open **Settings** › **Secrets**.
2. Type a name, such as `web-sudo`, and the value. Click **Store**.
3. Use it in a macro as `{{secret:web-sudo}}`.

For `sudo`, a macro needs three steps. This one restarts a service that you name:

```text
Send       sudo -k; sudo systemctl restart {{ask:Service}}\r
Wait for   [Pp]assword
Send       {{secret:web-sudo}}\r
```

`-k` makes `sudo` ask each time. Without it, the macro would wait for a question that does not come.

The first time a macro sends a secret in a terminal tab, Kairo asks whether to send it. In that tab it does not ask again for the same
secret.

Kairo does not show the value again. **Stored** lists the names, each with a **Delete**. The passwords and passphrases that Kairo remembers
for your hosts are in that list too. Beside each name is what uses it: hosts, folders, macros and aliases. Three texts need a word:

- **Uses not known: hosts.toml cannot be read:** the file has a mistake in it. Correct it before you delete a secret.
- **Used by aliases.toml:** that file has a mistake in it, and the name of the secret is in its text.
- **No host uses it; it may be for an address you typed:** a key's passphrase that you let Kairo remember for an address that is not in the
  host list. If you delete it, Kairo asks for the passphrase the next time.

> [!WARNING]
> Let the macro wait for the password question before it sends a secret. If a program shows what is typed, the secret is on the screen and
> in the log of the session.

On Linux this needs a [Secret Service](01-concepts.md#concepts.data). Without one, the page says that secrets are off.

The passwords of your hosts are a subject of their own: see [Passwords](11-ssh-hosts.md#hosts.passwords).

---

<!-- topic: macros.aliases -->
## Aliases

With the alias `ll` for `ls -la`, you type `ll /var/log`, press <kbd>⏎</kbd>, and the host receives `ls -la /var/log`.

To add one, open the Library, choose **Aliases** and click the **+** at the top. Type the word and the command, and choose **Every
session** or **This host**. All aliases are in **Settings** › **Library** › **Aliases**, where you can also limit one to folders.

- **The words after it,** if there are any, follow the command. To put them in another place, write `{{1}}`, `{{2}}` in the command. With
  `journalctl -fu {{1}}` for `jf`, `jf nginx` becomes `journalctl -fu nginx`.
- **To see the command first,** press <kbd>⌃Space</kbd>, on Linux <kbd>Ctrl+Space</kbd>. The word is replaced, and nothing runs yet.
- **To use the word itself,** begin the line with `\`.
- **If two aliases have the same word,** the one for the host counts before the one for its folder, and that before the one for all.

Kairo replaces only the first word of a line that you typed from start to end. It leaves the line alone after an arrow key, <kbd>Tab</kbd>,
a paste or a command from the history, and in programs that fill the terminal. It does not touch passwords.

---

<!-- topic: macros.triggers -->
## Triggers: act on what a terminal prints

A highlight rule can do more than colour a text. In **Settings** › **Terminal** › **Rule sets**, open a set with **Copy to edit** or
**Edit**. Each rule has a line **When it matches:**

- **notify** shows a notification of the system, if you are not looking at that terminal.
- **sound** plays a short sound.
- **run macro** runs a macro in the terminal where the text appeared.
- **at most every** says how many seconds pass between two actions of the rule in one terminal. It is 30 if you change nothing.

A trigger looks at new output only, also in tabs you do not see. It does nothing while a program fills the terminal or while a macro runs
there. A rule that matches more than 100 times in a minute is switched off in that terminal.

Be careful with **run macro**, and use only macros that do no harm:

- Any text that matches starts the macro, also text in a file you print or in a log that others write.
- The macro runs only where its **Hosts** and **Folders** fit. Elsewhere a line says that it is not for this terminal.
- If the macro sends a secret, Kairo asks every time, because the text that starts it comes from the host.

To have no triggers on one host, turn off **Highlight triggers act here (notify, sound, macro)** in its details. The colours stay.
[Highlight words in the output](10-terminals.md#terminals.highlighting) is about the rules themselves.

---

## What’s next

- [10-terminals.md](10-terminals.md): terminals, and highlighting in them
- [13-running-commands.md](13-running-commands.md): run a command from a note
- [11-ssh-hosts.md](11-ssh-hosts.md): passwords of hosts
