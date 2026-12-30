---
title: "When something is wrong"
description: "A file that is not found, a document you cannot change, a host that does not answer, and a copy of your data"
order: 19
reviewed: 1.14.0 0fb6224f
---

<!-- topic: help.overview -->
# When something is wrong

Look for what you see, then follow the link for the details. Most answers are one setting away.

---

<!-- topic: help.not-found -->
## A file or a word is not found

Go through these in order:

1. **Is the folder in Kairo?** It has to be in the list under **Files**, or inside one that is. If not, click **+** at the bottom, then
   **Add Folder…**
2. **Is the kind of file in the list?** Kairo lists only the types in **Settings** › **Files**. Add the one you miss there.
3. **Is it hidden?** Turn on **Show hidden files** in the same place.
4. **Is it left out?** An `.ignore` file, your own exclusions, and folders such as `node_modules` keep files out.
   [Which files are in it](01-concepts.md#concepts.index.files) has the whole list.
5. **Is the file over 10 MB?** The search then reads only its end. [Large files](04-finding-things.md#search.large-files) says how much.

If all of this is right, click **+**, then **Refresh Index**. The bottom of the sidebar shows the progress.

To search a folder that is not in Kairo, use **Find** with **Folder…**. It reads the disk itself.

---

<!-- topic: help.read-only -->
## A document cannot be changed

The bar above the text says why:

| What it says | Why, and what to do |
| --- | --- |
| **Showing the first 8 MB of…** | The file is larger than that. Saving a part would lose the rest |
| **Not valid UTF-8…** | Some characters cannot be shown. Saving would damage them |
| **Following…** | New lines are added as they come. Click **Stop** to change the text |
| **Opened to read** | The file was given to Kairo by another program, or is the log of a session |

<!-- topic: help.changed-on-disk -->
### Another program changed the same file

If you have changes that are not saved, Kairo does not replace them. The bar says **Changed on disk since you opened it**:

- **Reload** takes the file from the disk. Your changes are lost.
- **Keep Mine** goes on with yours. When you save, the other change is lost.

If the file was deleted, the bar says that this window has the only copy. **Save Again** writes it back.

---

<!-- topic: help.crash -->
## Kairo closed before I saved

Your text comes back when you open Kairo again. While you type, Kairo keeps a copy of it, about once a second.
In a file over 1 MB the copy is made about every ten seconds, so the last seconds of your typing may be missing there: 15 at most, as a rule.

The bar says **Unsaved edits came back after Kairo closed without saving them**. Look at the text, then choose:

- **Save** keeps it.
- **Revert** goes back to the file on the disk.
- **Save As…** is there for a document without a name.

If the file changed on the disk meanwhile, the bar asks as [above](19-when-something-is-wrong.md#help.changed-on-disk).

This is for a crash or a power cut. When you close a document and choose not to save, the copy is deleted too.

---

<!-- topic: help.connection -->
## A host does not answer

- **Try it outside Kairo.** Type `ssh` and the name of the host in any terminal. If it fails there too, the cause is not in Kairo. This does
  not work for a host that is kept in Kairo only.
- **Read the last lines in the terminal.** They are ssh's own. When a jump host is the cause, Kairo adds a line that names it.
- **Look at each step.** **Connect with Debug…** in the menu of the host shows what ssh does.
  [Connect with Debug](11-ssh-hosts.md#hosts.debug) explains it, and what to look out for before you give the report to someone.
- **It connects, then drops.** Set **Keep-alive** and **Reconnect when the connection drops**.
  [When a connection drops](11-ssh-hosts.md#hosts.reconnect) says where.

On a Mac, **No route to host** for a machine near you often means that macOS keeps Kairo from the local network. Kairo then says so in the
terminal. Allow it in **System Settings** › **Privacy & Security** › **Local Network**.

<!-- topic: help.passwords -->
### Kairo does not keep a password

Passwords are kept in the keychain of your system and nowhere else. On Linux this needs a [Secret Service](01-concepts.md#concepts.data). If
there is none, **Settings** › **Secrets** says that secrets are off.

If a message says that the password is not kept, it also says why:

- **The host was removed, or its address or login was changed** while the question was open. If the host is still there, connect
  again and keep the password then.
- **A mistake in `hosts.toml`:** the message names the file. Correct it, then connect again.
- **The keychain refused.** The message has its reason.

---

<!-- topic: help.data -->
## A copy of your data

Your documents are not in Kairo. They are files in your folders, so your usual backup has them.

Most of what Kairo keeps itself is in one folder: `~/Library/Application Support/oculus` on a Mac, `~/.local/share/oculus` on Linux. To make
a copy, quit Kairo first, then copy the folder. [Where Kairo keeps things](01-concepts.md#concepts.data) says what is in it.

- **`index.db` is often the largest file.** You can leave it out, but the list of your folders is in it: you then add them again.
- **Your labels are in the copy.** They are in `labels.db`.
- **Your tabs and the look of your notes are not in the copy:** the theme, the fonts, the highlight rules for files and other choices in
  **Settings**. The look of the terminals is in it. **Export…** in **Settings** › **Appearance** › **Themes** saves a theme.
- **Passwords are not in the copy.** They are in the keychain.

> [!WARNING]
> The folder holds the text of your files, the output of your sessions, the names of your hosts and the SQL you ran. Keep the copy as safe
> as the originals.

<!-- topic: help.move -->
### Move to a new computer

This is for two computers with the same system.

1. In **Settings** › **Appearance** › **Themes**, click **Save current look…**, then **Export…**. Highlight rules for files cannot be
   exported: copy their patterns into a note.
2. Write down the names of the secrets that your macros use. **Settings** › **Secrets** lists them.
3. Quit Kairo on both computers.
4. Copy the folder above to the same place on the new computer. If there is one already, replace it.
5. Copy your documents too, to the same paths, and `~/.ssh` if you want your ssh config and keys there.
6. Start Kairo. Import the theme, and type the passwords when you are asked.

If your documents have other paths there, add the folders again. **Settings** › **Labels** then lists the files whose labels have lost their
place. To take only the hosts, use **Move to another computer** in **Settings** ›
**Connections** instead. This also works between a Mac and Linux.

<!-- topic: help.settings-file -->
### My file types, exclusions or shortcuts are gone

If Kairo cannot read `config.toml`, it starts with the default settings and keeps the old file as `config.toml.invalid` in the same folder.
This can happen after a change by hand. Your folders are not in that file.

1. Quit Kairo.
2. Correct `config.toml.invalid`.
3. Give it its old name again, in place of any new `config.toml`.
4. Start Kairo.

---

## What’s next

- [01-concepts.md](01-concepts.md): folders, the index, and what is kept where
- [11-ssh-hosts.md](11-ssh-hosts.md): passwords, jump hosts and debugging
- [03-settings.md](appendices/03-settings.md): every setting
