---
title: "What’s new"
description: "What changed in each version of Kairo"
order: 20
reviewed: 1.14.0 0fb6224f
---

<!-- topic: whats-new.latest -->
# What’s new

---

<!-- topic: whats-new.1-14-5 -->
## 1.14.5

### Kairo uses less memory

- **A closed terminal gives its memory back.** It used to stay until you quit Kairo, so a window in which you opened and closed many
  terminals grew all day.
- **On the Mac, a terminal that you do not look at** takes less after half a minute. When you go back to it, it is as you left it.
- **Typing in a file of several MB** takes less memory, on the Mac much less, and writes less to the disk.
- **Diagrams give their memory back** five minutes after the last one was drawn. The next one takes a moment longer.
- **On Linux,** the memory used to open a large file is given back.

### Works differently

- **In a file over 1 MB, the copy of what you type** is made every ten seconds, not every second. Kairo still makes it at once when you go to
  another window. [19-when-something-is-wrong.md](19-when-something-is-wrong.md#help.crash) says more.

### Fixed

- **On Linux, diagrams are drawn again** after one that took more than a minute. Before, you had to start Kairo again.

---

<!-- topic: whats-new.1-14-0 -->
## 1.14.0

### Labels

- **Give your notes and files labels,** each with a name and a colour. Right-click a file or its tab and point at **Labels**. The file gets a
  dot in the lists, and its tab and page take the label's colour.
- **Click a label** in **Files** to see only its files, or type `label:` and its name in a search.
- **Settings** › **Labels** has them all, and lets you choose how much colour you see. The labels are kept by Kairo: your files are not
  changed. [03-the-window.md](03-the-window.md#window.labels) says more.

### New

- **Your highlight rules colour tables too:** CSV files, JSON lists and Excel sheets. In **Settings** › **Highlighting** you can turn that off,
  and turn it on for rendered Markdown. [06-logs-and-highlighting.md](06-logs-and-highlighting.md#logs.rules.where) says more.
- **Open sessions** at the top of the host list shows what is open in this window. Click one to go to its tab.
- **The number beside a host is green** while it is connected, and amber when a connection dropped.
- **A + after the last tab** opens a document, a terminal, a host or a database in that pane.
- **Run In** in the right-click menu of a text has your hosts in their folders, not in one long list. Where two have the same title, the name of
  the host is beside it.
- **Tab width** in the toolbar over a document: 2, 4, 6 or 8 spaces for this file. **Settings** › **General** has the list, where you can
  put other widths.
- **Auto-save every** 1 to 30 minutes, in **Settings** › **General**. It is off at first, and works with or without **Auto-save on focus loss**.
- **Cursor shape** and **Blinking cursor** for terminals, in **Settings** › **Terminal** › **Display**: a block, a bar or an underline.
- **Change Key…** beside **On-the-fly highlight** in **Settings** › **Highlighting** leads to its shortcut, to give it another key.
- **Reconnect a database** with <i data-icon="plug-zap"></i> **Reconnect** beside its name, or from the tab's menu. It works also
  when the old connection does not answer any more. [15-databases.md](15-databases.md#databases.kept) says more.
- **Sort and filter database rows by a column,** in a table and in the result of a query, as in a CSV file. The database does it, so it
  covers all rows. [15-databases.md](15-databases.md#databases.tables) says more.
- **Reset to Default…** in a host's or a database's details takes back everything you set for it. Its connection and its password stay.
- **The month in letters** in the names of new documents: `{MMM}` gives `JAN`, `FEB` or `MAR`. Choose it in **Settings** › **General** ›
  **Name template**.
- **Text in dark mode is a softer white** in documents and terminals, the same as in the rest of the window. Other colour schemes stay as
  they are.
- **A shell on a host has a server as its icon,** in the tab and in the search at the top. A shell on your own machine keeps the prompt.

### Fixed

- **A new document opened beside one with Windows line endings** could show the other document's text and not take what you typed.
  The same could happen when you went from such a document to another tab.
- **A new document has the cursor in it,** so you can start to write at once.
- **Auto-save on focus loss** also saves when you click another tab. The dot of a file that is not saved used to stay until you closed it.
- **The panels on the right go with their tabs:** the host's files are hidden while no pane shows a terminal, and the Library while none
  shows a terminal or a database. They come back as they were.
- **Windows line endings stay** when you edit a document that has them on every line. One typed letter used to change them all.
- **Undo still works** in a document after you went to another tab and came back.
- **Record** over a database is off while there is no row to show, for example after a query that failed.
- **reset** beside a setting in a host's details is one word again, not a column of letters.
- **Files with very long lines** open at once and stay quick, also with **Enable text wrap**: JSON written on one line, minified
  scripts, logs with a line of several MB. Before, the window could stand still for minutes while the highlight rules coloured the whole line.
- **With many tabs open,** going to the next one takes about half the time.
- **A tunnel that you stop or delete** while it connects does not go on running.
- **A secret that you paste** at a hidden question while you record a macro stays out of it, also when a program prints it later.
- **A macro does not type a secret** when the keychain takes more than 30 seconds to answer. Before, the secret could end up in the shell
  when the question for it was gone.
- **If Kairo cannot keep "Don't ask again" for a host,** it says so.
- **The certificate of an FTP server** is not kept if its host was changed to another address while Kairo asked about it.
- **Skein's import** says which FTP and database passwords it left out.

---

<!-- topic: whats-new.1-13-0 -->
## 1.13.0

### A password belongs to its host

- **The password Kairo keeps for a host, and the permission to run text there without a question,** now belong to the host itself and not to
  its name. You can rename a host, also while it asks for its password, and make a new one with the old name: nothing gets mixed up.
- **If you remove a host,** its password is deleted from the keychain too, unless something else uses it. Before, only that of a PostgreSQL
  host was.
- **Import…** that sends a host to another address makes Kairo ask for its password again, also if its folder has one, and ask before it
  runs text there.
- **The import from Skein** gives a host no password from Skein if it has another address in Kairo.
- **If a host is removed or gets another address while Kairo asks for its password,** the password is not kept, and a message says why.
- **Settings** › **Secrets** says what uses each password.

### If you removed a host before

Its password may still be in the keychain. Look in **Settings** › **Secrets** for names such as `login-web1` or `ftp-web1`, with the name of
a host that you no longer have, and click **Delete** beside them. A new host with the old name does not get such a password, also if you
leave it there.

### Works differently

- **`hosts.toml`:** Kairo moves `login_secret` and `run_without_asking` of each host out of this file, and first copies the file to
  `backups/hosts.toml.before-ids`. You are not asked for any password again. A line that you write by hand for a host in the list still
  works, and is moved too. [11-ssh-hosts.md](11-ssh-hosts.md#hosts.passwords) says more.
- **If Kairo cannot read `hosts.toml`,** you can remove a host all the same. Its password then stays in the keychain, and a message says so.
- **If you go back to an older version,** it asks for the passwords of your hosts again, and asks before it runs text there.

### Fixed

- After you renamed a host, `kairo run` could type into its open terminal without a question, if a new host with the old name allowed that.
  The question now belongs to the host of the terminal.
- While ssh waited, for example for the password of a jump host, a host could be removed and another one made with its name. The password
  of the new one could then go to the old server. Now Kairo asks.

---

<!-- topic: whats-new.1-12-0 -->
## 1.12.0

### Your hosts are safer

- **A host you remove** no longer passes its password on to a new host of the same name, nor the permission to run text there without a
  question. The new host asks for both. The colours and other settings are still there for it. The old password stays in the keychain until
  you delete it in **Settings** › **Secrets**.
- **A host you rename** takes its password, that permission and its settings along. A new host with the old name does not get them.
- **Two hosts no longer share a password by accident.** If you rename `web1` and make a new `web1`, the password of the new one is kept apart,
  as `login-web1-2`. It is the same for FTP hosts. [11-ssh-hosts.md](11-ssh-hosts.md#hosts.passwords) says more.
- **Import…** of hosts does not give a new host the password or the permission of a removed one. When it renames a host, the settings and
  tunnels go along.
- **If Kairo cannot read `hosts.toml`,** it does not remove, rename or import hosts. The message says what is wrong in the file.

### If you removed a host before

A host that you removed with an earlier version may still have left its password and its permission behind. This matters only if you make a
new host with the same name. Then do this once:

- In **Settings** › **Secrets**, delete the entry `login-` with the name of the host. If you renamed a host that had this name, that one
  asks for its password again too.
- In **Details and Settings…** of the new host, turn on **Ask before another app runs text here (kairo run)**.

### New

- **Query bar:** with a database in front, <i data-icon="zap"></i> **Query bar** in the title bar shows or hides the bar with your saved
  queries. [15-databases.md](15-databases.md#databases.queries) has the details.
- **Settings** › **Shortcuts** also lists what the mouse does with a key held, and the keys of a search.

### Works differently

- **The Library of a database** opens from the right end of the query bar, as that of a terminal does from the macro bar. Before, its button
  was at the top of the tab.
- **The menu Session** has **Macro or Query Bar** in place of **Macro Bar**.
- **The pages of Settings** have another order: first those for the whole app, then those for documents, then those for hosts and databases.
- **The sidebar:** Hosts, Files and Find have their icons, names and numbers in the same columns.

Some settings have another name or place:

| Before | Now |
| --- | --- |
| **Paths & files** | **Files** |
| **Indexed paths** and **Indexed file types** there | **Indexed folders** and **File types** |
| **Terminal** › **Highlighting** | **Terminal** › **Rule sets** |
| **Tools** › **Show hints** and **Invisible characters** | **Tools** › **In the text** |
| The details under the switch to write your ssh config, in **Connections** | Behind the line **What Kairo writes, and what it never touches** |
| The list of keys in **About** | **Shortcuts** |

**Fonts** is now the second tab in **Appearance** and in **Terminal**.

### Faster

- In a database with thousands of tables, **Record** marks the keys of a table sooner: it no longer looks at the tables around it.

### Fixed

- A SQLite file with far too many foreign keys, or with very long names in them, no longer takes up a lot of memory. **Relations** says when
  they cannot be drawn.

---

<!-- topic: whats-new.1-11-0 -->
## 1.11.0

### New

- **Record:** one row of a table or of a result by itself, beside the rows, with long text and JSON easy to read. From a foreign key you go
  to the row it points to. [15-databases.md](15-databases.md#databases.record) has the details.
- **An icon on every tab,** in the colour of what the tab holds: blue for a document, green for a terminal or the files of a host, purple
  for a database. The **Tab colour** of a host goes first.
- **A PostgreSQL host from a link:** paste a link that starts with `jdbc:postgresql:` or `postgres://` into the form, and Kairo fills in the
  fields.
- **Duplicate… and Edit…** are in the right-click menu of a host and of a database. [11-ssh-hosts.md](11-ssh-hosts.md#hosts.add) says what a
  duplicate takes along.
- **Folders in the host list** can be dragged into the order you want.
- **Save beside each query:** with several queries in the editor, you can save one by itself.
- <kbd data-key="helpHere">F1</kbd> opens this guide at the right part in **Relations** and in the **Library** too.

### Works differently

- **Query, Rows, Structure and Relations** are icons at the top of a database tab. The chosen one also shows its name.
- **The SQL editor** has the **Font size** and **Line height** of **Settings** › **General**. Its text was always 12 pixels before.
- **Toolbars and status bars** are a little darker than the row of tabs, so that the tabs stand out.
- **Pinned documents** are blue. Before, their colour said what kind of file it was, as in the sidebar. The icon still does.
- **A query of more than 256 KB** is not saved, and a message says so. Before, it was saved, but the Library did not show it.

### Fixed

- A SQLite table with thousands of foreign keys and indexes no longer keeps its tab busy for long in **Relations**.
- The rows no longer show in a thin line above the names of the columns.
- The bar with your saved queries is as low as the row of tabs, also when it has more buttons than fit.

---

<!-- topic: whats-new.1-10-0 -->
## 1.10.0

### New

- **Relations:** a drawing of how the tables of a database point to each other, around one table or for a whole schema. You can export it as
  a note, PNG or SVG. [15-databases.md](15-databases.md#databases.relations) has the details.
- **Each query has its own Run button and keeps its result.** With several queries in the editor, there is a tab for each result. A tab
  holds 10 results at most, fewer if they are very large.
- **The Library** has your macros, saved queries and aliases in one list, and **Settings** › **Library** is the one page to edit them.
  A query can now have an icon, a colour and a description, as a macro can, and you can export and import it.
- **A default for a value that is asked for:** ``{{ask:Status:`open`}}`` uses `open` if you leave the field empty, in macros and in queries.
- **The bar of a database tab** keeps its buttons in one place. The padlock says whether the tab can change data.

### Works differently

- **A saved query you choose goes below the text in the editor,** with its name and description as a comment. Before, it took the place of the
  text. A statement from **History** goes below too.
- **Settings** › **Macros** is now **Settings** › **Library**.
- **Run when chosen** counts for a click in the Library too, not only for the shortcut and the button on the bar. It still only reads.
- **The Library** closes with the last database tab, if you opened it from one.
- **Buttons where one of a group is chosen,** such as **Rows** and **Structure**, show the chosen one in the accent colour.

### Your data is safer

- **SQL that may hold a token or a key is not kept,** neither in the history nor with the tab. Before, only the word `password` and a login in
  an address were looked for. The bar says **Not kept** when a text is gone after a restart.
- **Old statements that may hold a secret are deleted** from the history at the first start, for good. Copies stay in Kairo’s own daily
  backups until newer ones take their place: it keeps seven.

### Good to know

- **If you go back to 1.9.1,** it does not read a saved query that has an icon, a colour or a description. The file stays as it is.

### Fixed

- In the SQL editor, a long line that was scrolled sideways showed through the line numbers.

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
