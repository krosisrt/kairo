---
title: "Remote files"
description: "Browse the files of a host, upload and download them, and connect to FTP servers"
order: 12
reviewed: 1.14.0 0fb6224f
---

<!-- topic: remote-files.overview -->
# Remote files

Kairo shows the files of a host you reach with ssh. You can look around, upload, download, rename and delete. Nothing has to be installed on
the host: Kairo asks its ssh server for the files, over SFTP, the file transfer that belongs to ssh.

It uses the `ssh` program of your system, so your ssh config, keys and jump hosts work as in a terminal. The files have a connection of
their own, so you may be asked to log in once more.

---

<!-- topic: remote-files.open -->
## Open the files of a host

There are two ways:

- **Beside the terminal:** click <i data-icon="folder-open"></i> **The host’s files** in the title bar, or press
  <kbd data-key="hostFiles" data-in="terminal">⌘⇧E</kbd>. The Files panel opens on the right and shows the host of the terminal you are in.
  It stays while a pane shows a terminal, also when you write in another pane. Without one it is hidden until you go back to a terminal.
- **In a tab of its own:** right-click the host in the sidebar, then **Open Files**. This Files tab does not need a terminal.

The panel is for ssh terminals. For a local shell it only says that there is nothing to show.

<!-- topic: remote-files.browse -->
### Look around

Double-click a folder to open it. <i data-icon="arrow-up"></i> **Up** goes one folder up, and a click on a part of the path goes there. To
type a path, double-click the path, type and press <kbd>⏎</kbd>.

- **Hidden files** shows the names that start with a dot.
- <i data-icon="refresh-cw"></i> **Refresh** reads the folder again. The list does not follow changes that others make on the host.
- <i data-icon="ellipsis"></i> **More**, or a right-click on an empty place, has **Upload…**, **New Folder…** and **Copy Path**.

An arrow after a name marks a link. Click to select, with <kbd>⇧</kbd> for a range, with <kbd>⌘</kbd> for one more. On Linux that is
<kbd>Ctrl</kbd>.

<!-- topic: remote-files.follow -->
### Follow the terminal

With **Follow the terminal** on, the panel changes its folder when you use `cd` in the terminal. The other way round, right-click a folder
and choose **cd Here**: Kairo writes the command into the terminal, and you press <kbd>⏎</kbd>. A Files tab has neither, because no terminal
belongs to it.

This works when the shell of the host tells the terminal which folder it is in. Many do. If yours does not, Kairo can set it up:

1. In **Settings** › **Connections**, turn on **Offer to set up shells that do not report their folder**.
2. Open the panel beside a terminal of that host. After a few seconds it says that it cannot follow the shell.
3. Click **Set It Up…** and confirm. Kairo adds a few lines to the end of `~/.bashrc` or `~/.zshrc` on the host.

The lines work in sessions that start after that. Shells other than bash and zsh cannot be set up this way.

---

<!-- topic: remote-files.transfers -->
## Upload and download

<!-- topic: remote-files.upload -->
### Upload

Drop files or folders on the panel. They go into the folder it shows. If a name is there already, Kairo asks:

- **Replace** puts the new file in the place of the old one. A folder is merged: files with the same name are replaced, the others stay.
- **Keep Both** gives the new one another name, such as `notes 2.txt`.
- **Skip** leaves out what is there already. A folder that is there is left out with everything in it.

**Upload…** lets you choose files instead. It does not take folders. When a name is taken, it asks in the same way.

> [!WARNING]
> The old file stays until the new one is there in full. There are exceptions: a file that belongs to another login or group, and a host
> that lets Kairo make no second file beside it, or rename none. Over FTP also a link, and a file whose permissions Kairo cannot give to the
> new one. There **Replace** writes straight over the file, and if the upload stops halfway, the old one is lost. For a file that matters,
> give the old one another name first: [Change a file](12-remote-files.md#remote-files.change).

<!-- topic: remote-files.download -->
### Download

Double-click a file, or right-click and choose **Download**. It goes to your Downloads folder, or to the one you choose under
**Downloads go to** in **Settings** › **Connections**. **Download To…** asks for a folder each time.

A folder comes with everything in it. A download never writes over a file on your computer: it keeps both. On a Mac you can also drag files
and folders out of the panel to the Finder.

If the folder you chose is not there, for example because a disk is not connected, the download fails and Kairo says so. It does not save
somewhere else.

<!-- topic: remote-files.progress -->
### While it runs

Each transfer has a line at the bottom, with **Stop**. When a download is done, **Reveal** shows the file on your computer. Lines that are
done go away by themselves. Lines that failed or were stopped stay until you clear them.

- **Stop** deletes the incomplete file on the side it was going to.
- A transfer that failed does not go on where it was: start it again.
- Until a file is complete it has another name, which ends in `.kairo-part`. If the connection drops, one can stay on the host, where it
  is hidden. You can delete it.
- When you quit while a transfer runs, Kairo asks first. Quitting stops it.
- Links inside a folder are left out, in both directions.

Kairo notes each transfer in `transfers.log`, next to the session logs of the host: when, which way, the path on the host, the size and the
result. It never notes what is in the file. Nothing is noted while **Log sessions** is off for the host.

---

<!-- topic: remote-files.change -->
## Rename, delete, change

The menu of a file has **Rename…** and **Delete…**. A name that is taken is refused.

**Delete…** asks first and cannot be undone. There is no trash on the host. A folder goes with everything in it. For a link, only the link
goes.

Kairo does not open a file of a host for editing. Use an editor in the terminal, or change it on your computer:

1. Download the file, and drag it from your Downloads folder onto the window. It opens in a tab.
2. Change it and save.
3. On the host, right-click the old file, choose **Rename…** and call it for example `app.conf.old`.
4. Drop the changed file on the panel. When all is well, delete the old one.

You can do here what your login may do. A file that belongs to root, such as most in `/etc`, cannot be replaced this way: upload it to your
home folder, then copy it with `sudo` in the terminal. Permissions are not shown and cannot be changed here: use `chmod` there.

---

<!-- topic: remote-files.ftp -->
## FTP servers

Some devices and web hosts have no ssh, only FTP. Click **+** at the bottom of the host list, then **New FTP Host…**. An FTP host opens as a
Files tab, because it has no terminal. It is kept in Kairo and never written to your ssh config.

**Security** decides how the connection is protected:

| Choice | What it does | Port |
| --- | --- | --- |
| **FTPS** | Starts as FTP and is encrypted before the password is sent | 21 |
| **FTPS, implicit** | Encrypted from the start, for older servers | 990 |
| **FTP, unencrypted** | Nothing is encrypted | 21 |

> [!WARNING]
> With **FTP, unencrypted**, your password and your files can be read by anyone on the network between you and the server.

- **Password:** you are asked when it connects. For a host in the list you can keep it in the keychain. **Settings** › **Secrets** lists it
  as `ftp-` with the name of the host, and with a number after it if the password of another host has that name. If you remove the host or
  change its address while the question is open, the password is not kept, and a message says so.
- **Certificate:** when your system does not trust the one of the server, Kairo shows its fingerprint and asks. For a host in the list it
  remembers your answer.
- **Passive mode** is on, which most servers need. Turn it off only if the server asks for it.
- **Latin-1 names (old servers)** is for servers that do not write file names in UTF-8.

To connect once, click **+**, then **Quick Connect…**, and type an address such as `ftps://anna@files.example.com/upload`. With `ftp://` the
connection is not encrypted. Leave the password out of the address: Kairo asks for it. If you type one there, Kairo takes it out, or refuses
the address when it cannot tell where the password ends.

---

## What’s next

- [11-ssh-hosts.md](11-ssh-hosts.md): add a host, keep a password, go through a jump host
- [10-terminals.md](10-terminals.md#terminals.overview): the terminal beside the panel
- [16-session-logs.md](16-session-logs.md#session-logs.overview): what Kairo keeps of your sessions
