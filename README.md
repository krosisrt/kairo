# Kairo

Your notes, logs and terminals in one window, for macOS and Linux. Kairo finds things in your
folders as you type, and connects to your servers with your own `ssh`. Files and terminals are
tabs of the same window, side by side if you like.

It runs on macOS 13 or later on Apple silicon, and on Linux from Debian 12 or Ubuntu 24.04 on. The
[latest release](https://github.com/krosisrt/kairo/releases/latest) has a `.dmg` for the Mac, and a
`.deb` and an AppImage for Linux on 64-bit Intel and AMD computers.

## Files

- **Search** every indexed folder as you type, and find and replace across files.
- **Preview** Markdown as you write, with Mermaid and PlantUML diagrams and Marp slides, in light
  or dark. Footnotes, formulas and links between notes work too.
- **Preview CSV files and JSON lists as a table**: sort, filter, search, total and group
  them, find duplicate rows, and edit the CSV ones, with the text a click away.
- **Open Excel files** (.xlsx, .xlsm) in the same table, read-only: every sheet, its formulas and
  number formats, and their text in the search.
- **Label** files with a name and a colour, and see or search only those with a label. The files
  themselves are not changed.
- **Read logs**: highlight what matters with your own rules, in tables too, and see in the title
  bar when a log has changed.
- **Navigate** code and traces: go to a definition, find references, open the file a stack trace
  points to.
- **Test** a regular expression in ten engines side by side: Rust, JavaScript, PCRE2, Python, Go,
  Java, .NET, Perl, PostgreSQL and grep. On Linux, Java and .NET have to be installed.
- **Work with the selected text**: JSON and YAML, dates and time zones, IP addresses and ranges;
  insert a UUID or the current time.

## Terminals and servers

- **Connect** to the hosts in your `~/.ssh/config`, or any you type: your keys, agent and jump
  hosts work as they do in a shell. A password is kept only if you ask for it, in the system's
  keychain.
- **Run** a command from a note in a terminal beside it, on this computer or on a host.
- **Arrange** terminals in tabs, split panes and several windows, and type into all the ones of a
  window at once.
- **Spot what matters**: highlight output with your own rules, and get a notice or a sound when
  a pattern appears, and a notice when a long command finishes in another tab.
- **Repeat** commands with macros, recorded or written: from a button on a bar, a keyboard shortcut
  or the Library, one list with your macros, saved queries and short aliases for long commands.
- **Move files** over SFTP, FTP and FTPS, beside the terminal or in a tab of their own.
- **Query databases**: PostgreSQL, directly or through one of your hosts, and SQLite files, opened
  like any other file. A JDBC link fills in the connection. Each query keeps its result, and exports
  to CSV or JSON. Sort and filter the rows by a column. Read a row by itself and follow its foreign
  keys. Relations draws how the tables point to each other. A query tab only reads until you choose Unlock.
- **Forward ports** through a host with tunnels that can start with Kairo and reconnect when they
  drop.
- **Look back**: the output of every session is kept for 90 days, 5 GB at most, to replay or to
  open as a file. It holds what the screen showed, a password typed in plain sight too. Logging
  can be turned off, for all hosts or for one.

## Make it yours

- Themes, accent colours, terminal colours and fonts, colours and icons for each host, and on
  macOS a see-through window.
- Settings › Shortcuts lists every key. Kairo's own can be changed.
- **Help is built in**: F1 opens the guide at the part about what is in front.
- **From a terminal**, `kairo` opens files and runs commands in the app. On a Mac, Settings ›
  General installs it.
- **Coming from Skein?** Kairo offers to bring over your hosts, macros, saved queries, tunnels,
  logs and passwords. Skein's own files stay as they are.

All rights reserved.
