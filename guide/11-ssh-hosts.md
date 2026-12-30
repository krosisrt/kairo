---
title: "SSH hosts"
description: "The host list and your ssh config, passwords, jump hosts, tunnels, and finding out why a connection fails"
order: 11
reviewed: 1.14.0 0fb6224f
---

<!-- topic: hosts.overview -->
# SSH hosts

**Hosts** in the sidebar lists the machines you connect to. Kairo makes the list from your ssh config and connects with the `ssh` program of
your system, so what works in another terminal works here.

---

<!-- topic: hosts.list -->
## The list

Click a host to connect in a new tab. Drag it to the edge of a pane to connect there.

Right-click a host for more:

- **Connect in a New Pane on the Right**
- **Open Files** shows the files of the host in a tab.
- **Connect with Debug…** and **Add Tunnel…** are described below.
- **Pin** keeps it at the top of the list.
- **Edit…** changes the connection: its address, user, port and so on.
- **Duplicate…** makes a new host from this one: [Add a host](11-ssh-hosts.md#hosts.add).
- **Details and Settings…** shows what ssh uses for this host, and what you can set for it in Kairo: its colour and icon, the colours of its
  terminal, whether its sessions are logged. **Reset to Default…** there takes back all of this. The connection and the kept password of
  the host stay.

**The number beside a host** counts its open tabs: green while connected, amber when a connection dropped or failed, without a colour
when all its sessions have ended.

**Open sessions,** under the pinned hosts, lists what is open in this window: terminals, files of hosts and databases. Click one to go to its
tab. (A click on a host in the list opens a new one.) The **×** closes it. The section is there only while something is open.

To connect once to a machine that is not in the list, click **+** at the bottom, then **Quick Connect…**, and type `user@host:port`.

<!-- topic: hosts.folders -->
### Folders

Hosts are grouped in folders. These are groups in the host list, not folders on a disk. In the ssh config, a comment such as
`## Web servers` starts a folder for the hosts below it. Hosts in an included file without such a comment get a folder with the name of the
file.

You can also make folders yourself: click **+**, then **New Folder…**, and use **Move to Folder** in the menu of a host. Kairo keeps these
folders itself, and your ssh config does not change.

Click the name of a folder to fold it. It then shows how many hosts are in it. Drag it by its name to put it before or after another one.
**Hosts**, with the hosts in no folder, stays first.

To make production machines stand out, right-click their folder and choose **Folder Settings…**:

- **Colour** and **Icon** are for the list.
- **Terminal tint** gives the terminals of its hosts a shade of that colour.
- **Warn in the title bar** colours the title bar and shows the name of the folder while one of its hosts is in front. Databases in the
  folder then ask for **Commit** before they keep a change: [15-databases.md](15-databases.md#databases.commit).

---

<!-- topic: hosts.ssh-config -->
## Kairo and your ssh config

Kairo reads `~/.ssh/config` and the files it includes. When one of them changes, the list changes too.

A block such as this one is a host:

```text
Host web1
  HostName 192.0.2.10
  User anna
```

A block with a pattern, such as `Host *` or `Host web-*`, is not in the list as a host. Its options still apply when you connect.

<!-- topic: hosts.add -->
### Add a host

Click **+** at the bottom of the list, then **New SSH Host…**. Only **Name** and **Address** matter in most cases. **Keep it in** decides
where the host goes:

- **Kairo only:** the host is not written to any ssh file. Other terminals do not know it.
- **Kairo and ~/.ssh/config:** `ssh` with that name works in any terminal too. For this you have to let Kairo write.

**To start from a host you have,** right-click it and choose **Duplicate…**. Change what is different, then add it. Its colour, its icon and
what you set for its terminals come along. These do not:

- a password kept in the keychain, and the tunnels
- that text from notes and other programs runs there without a question: Kairo asks again for the new host
- options in its block of the ssh config that the form has no field for. The form names them.

If you want Kairo to keep the password, change **Login prompts** before you connect: [Passwords](11-ssh-hosts.md#hosts.passwords).

<!-- topic: hosts.edit -->
### Change or remove a host

Right-click the host and choose **Edit…**. For a host that Kairo keeps, **Details and Settings…** has **Remove…**. For what is in the ssh
config, Kairo has to be allowed to write. You see each change to that file before it is made.

**If you change the name,** what you set for the host goes along: also a password that Kairo keeps, and that text from other programs may
run there without a question. Both also stay when you change the address with **Edit…**: the new address is then sent the kept password.

**If you remove a host,** its password and the passphrase of its key are deleted from the keychain too, unless something else uses them:
another host, a folder, a macro or an alias. To be sure that they are gone, look at the list in **Settings** › **Secrets**. A new host with
the same name asks for its password, and asks before it runs text. The colours and other settings of the old one stay, and the new one has
them.

**If you import hosts** with **Import…** in **Settings** › **Connections**, a host that you have already is updated from the file. When the
file sends it to another address, Kairo asks for its password again, and asks before it runs text there. For a new host in the file, see
[One password for a folder](11-ssh-hosts.md#hosts.passwords.folder).

Colours and other settings of a host are in the file `hosts.toml`. If Kairo cannot read it, for example after a change by hand, it does not
rename or import hosts, and the message says what is wrong. Until you correct the file, ssh hosts ask for their passwords, and Kairo asks
before it runs text on any host. You can remove a host, but its password then stays in the keychain, and a message says so.

<!-- topic: hosts.ssh-config.write -->
### Let Kairo write to it

Kairo does not write to your ssh config until you turn on **Let Kairo add and edit hosts in ~/.ssh/config** in **Settings** ›
**Connections**, or click **Turn On Writing** in the dialog for a new host. If you also have the Skein app, quit it first: both write the
same file.

After that:

- You see every change before it is written, line by line.
- New hosts go to a file of their own, `~/.ssh/config.d/skein.conf`. Your config gets one line at its top that includes it.
- The files are copied to `~/.ssh/.skein-backups` first. The last ten copies of each are kept.
- Kairo checks the result with `ssh`. If the check fails, it puts the files back.

Blocks with a pattern, `Match` blocks and files outside `~/.ssh` are never changed.

<!-- topic: hosts.review -->
### When the config and Kairo disagree

If a host disappears from your config, Kairo keeps it, marks it and waits for you. It does the same when you changed by hand a block that
Kairo wrote, or when a new block has the name of a host you keep in Kairo only.

Click **+**, then **Review Changes**. For each host you can choose what to do, for example **Keep in Kairo Only**, **Remove** or
**Use the File's**.

---

<!-- topic: hosts.passwords -->
## Passwords and keys

At first ssh asks for a password or passphrase in the terminal, as anywhere else.

Kairo can ask in a dialog instead, and keep the answer: in **Settings** › **Terminal**, set **Login prompts** to **In Kairo's dialog**. In
the dialog, turn on **Remember in the keychain**. On Linux this needs a [Secret Service](01-concepts.md#concepts.data). It does not work for
[mosh hosts](10-terminals.md#terminals.own-shells).

A password you keep:

- is stored in the keychain of your system, never in a file
- answers only the host it was kept for. Only one that you set [for a folder](11-ssh-hosts.md#hosts.passwords.folder) is for several
- is sent once for each connection. If the host refuses it, the dialog asks you.

To forget one, open **Settings** › **Secrets** and click **Delete** beside its name. The password of `web1` is called `login-web1`, and
the passphrase of its key `key-web1`. A host that gets another name keeps its password under the old one. If you then make a new `web1`,
its password is called `login-web1-2`. The list says what uses each.

A host can change while its question is open, for example because you remove it or give it another address in another window. Then Kairo
sends it no kept password, and does not keep the one you type. The dialog may have no **Remember in the keychain**, or a message says why
the password is not kept.

If you write `login_secret` or `run_without_asking` for a host into `hosts.toml` yourself, Kairo moves the line into its host list and
takes it out of the file. This needs the host to be in the list already: what the file says under the name of a host that you add later
is not used.

The question whether you trust the key of a new host is always yours to answer.

<!-- topic: hosts.passwords.folder -->
### One password for a folder

The ssh hosts of a folder can share one password. Store it in **Settings** › **Secrets**, for example as `prod-login`. Then write this into
`hosts.toml`, with the name of the folder:

```toml
[group."Production"]
login_secret = "prod-login"
```

Every ssh host in the folder that has no password of its own then uses this one. Under `[defaults]`, the line is for every ssh host. Kairo
leaves these lines in the file. If a host refuses the password and you keep another one in the dialog, that one takes its place for the
whole folder.

> [!WARNING]
> This is also true for a host that comes into the folder later: one that you add or move there, and a new one from **Import…** if the file
> puts it in that folder. Its server is sent the password of the folder when you connect and accept its key. Look at the address of such a
> host before you connect.

A host that **Import…** sent to another address does not use it: Kairo asks for its password until you keep one for it.

---

<!-- topic: hosts.jump-hosts -->
## Jump hosts

Some machines can only be reached through another one. Put that one in **Via (jump host)** when you add or edit the host: the name of a host
that you have, such as `gateway`. In the ssh config it is the `ProxyJump` option:

```text
Host db1
  HostName 198.51.100.20
  ProxyJump gateway
```

The bar at the bottom of the terminal and the details of the host show the way the connection takes. If the jump host wants a password, you
are asked for it separately, and Kairo cannot keep it for this way. With a key there is no such question.

> [!NOTE]
> A jump host that you keep in Kairo only is passed to ssh with its user, address and port. Its key is not. If it needs one, write the host
> to your ssh config.

---

<!-- topic: hosts.reconnect -->
## When a connection drops

The tab stays, with what was on the screen. Press <kbd>⏎</kbd> in it to connect again.

To have this happen by itself, set **Reconnect when the connection drops** in **Settings** › **Terminal**, or for one host in its details.
Kairo then tries up to ten times, with longer and longer waits. A login that fails right away is not tried again. **Keep-alive**, in the
same place, sends a small message at the interval you set, which keeps some connections from being cut. It has no effect for mosh hosts.

---

<!-- topic: hosts.tunnels -->
## Tunnels

A tunnel makes a port reachable through a host. Choose **Add Tunnel…** in the menu of the host. There are three kinds:

| Kind | What it does |
| --- | --- |
| **Local** | A port on this computer leads to an address that the host can reach |
| **Remote** | A port on the host leads back to an address that this computer can reach |
| **SOCKS** | A proxy on this computer: a port that other programs, such as a browser, can send their connections through. They then reach what the host can reach |

An example: a database listens on `db1`, port 5432, and only `gateway` can reach it. Make a **Local** tunnel on `gateway`, with
**Port here** 5432 and **Leads to** `db1:5432`. While the tunnel is up, connect to `127.0.0.1:5432` on your computer. To open a database in
Kairo you do not need a tunnel: [Databases](15-databases.md#databases.postgresql) can go through a host.

Another one: a web page that `web1` shows only to itself, on port 80. Make a **Local** tunnel on `web1`, with **Port here** 8080 and
**Leads to** `localhost:80`. `localhost` is `web1` here. Then open `http://127.0.0.1:8080` in your browser.

Your tunnels have their own section in the list. Click one to start it, click again to stop it. If it fails, the reason is under it. To
change a tunnel, stop it first.

- **Start when Kairo starts** saves you the click.
- **Keep it up: reconnect when it drops** tries again until you stop it. It gives up when the host refuses the login or its key has changed.

Tunnels end when you quit Kairo.

---

<!-- topic: hosts.debug -->
## Connect with Debug

When a connection fails and you do not see why, choose **Connect with Debug…** in the menu of the host. Then choose how much ssh reports:
`-v` shows the steps of the connection, `-vv` and `-vvv` show more. Kairo opens a connection of its own and shows the report in a panel
under the terminal. **Problems** in the panel leaves only errors and warnings. Mosh hosts do not have it.

The report is kept with the logs of the session.

> [!WARNING]
> Read the report before you give it to someone. It names your key files and the server, and repeats the lines of your ssh config for this
> host.

<!-- topic: hosts.own-network os=mac -->
### A host on your own network cannot be reached

macOS asks whether a program may use the local network. If you said no, ssh cannot reach machines near you, although other connections work.
Open **System Settings** › **Privacy & Security** › **Local Network** and allow Kairo.

---

## What’s next

- [12-remote-files.md](12-remote-files.md): the files of a host
- [15-databases.md](15-databases.md): a database, also through a host
- [04-finding-things.md](04-finding-things.md): connect from the search field
- [18-coming-from-skein.md](18-coming-from-skein.md): bring hosts over from Skein
