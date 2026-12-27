---
title: "Databases"
description: "Look into SQLite files and PostgreSQL servers, run and save queries, change data safely, export rows"
order: 15
reviewed: 1.9.1 cfe9e124
---

<!-- topic: databases.overview -->
# Databases

Kairo opens SQLite files and PostgreSQL databases in a tab. You can look at the tables, run SQL, save your queries and write the rows to a
file. A tab only reads until you unlock it.

---

<!-- topic: databases.open -->
## Open a database

<!-- topic: databases.sqlite -->
### SQLite

Click a file that ends in `.db`, `.sqlite`, `.sqlite3` or `.db3` in **Files**. If it is a SQLite database, it opens as one. If not, Kairo
shows it as any other file.

To have it in the host list, click **+** at the bottom of that list, then **New SQLite Database…**. Give it a name and choose the file. A
file that does not exist is an error: Kairo never makes a new database.

<!-- topic: databases.postgresql -->
### PostgreSQL

Click **+** at the bottom of the host list, then **New PostgreSQL Host…**.

- **Connect through:** an ssh host that can reach the database, or **Directly**. With an ssh host you need no tunnel, and nothing listens on
  your computer. **Server** is then the address as that host sees it, often `localhost`.
- **Database:** if you leave it empty, it is the one with the name of the user.
- **Password:** kept in the keychain. If you leave it empty, you are asked when it connects.
- **Encryption (TLS):** see below.

| Choice | What it does | Set at first |
| --- | --- | --- |
| **Required** | Always encrypted, and the certificate of the server is checked | for a direct connection |
| **When offered** | Encrypted if the server can. The certificate is not checked | through an ssh host |
| **Off** | Not encrypted by the database. Through an ssh host, ssh still protects the way to that host | |

> [!WARNING]
> Without an ssh host, **Off** sends your password, your queries and the rows so that anyone on the network can read them. **When offered**
> does the same if the server has no encryption, and does not check who answers.

With **Required**, if your system does not trust the certificate, Kairo shows its fingerprint and asks you.

**Test** tries what you typed, and keeps nothing.

---

<!-- topic: databases.tables -->
## Look at tables

The tables and views are on the left. <i data-icon="panel-left"></i> **Tables and views** hides them. **Find a table…** looks in every
schema. For PostgreSQL the list also shows about how many rows a table has, as the server estimates it.

Click a table. The buttons at the top choose what you see:

- **Rows** shows 500 rows at a time.
- **Structure** shows the columns, indexes and constraints. For a view it shows its query.
- **Query** goes back to the editor. Your text and its rows are still there.

To see only some rows, type a condition in the filter, as after `where` in SQL, and press <kbd>⏎</kbd>:

```sql
status = 'waiting' and total > 100
```

Rows come in the order of the primary key. **Lowest first** turns the order around. A SQLite table usually comes in the order of its row
numbers. A PostgreSQL table without a key has no fixed order, so the next page can repeat or miss a row.

You cannot edit rows in the grid. To change data, write SQL.

---

<!-- topic: databases.sql -->
## Run SQL

Write in the editor, then click <i data-icon="play"></i> **Run** or press <kbd>⌘⏎</kbd>, on Linux <kbd>Ctrl+⏎</kbd>. Kairo runs the
selection. Without one, it runs the statement the cursor is in. It runs one statement at a time.

While you type, it offers the names of tables and columns. <kbd>Tab</kbd> takes one.

After a moment, **Stop** takes the place of **Run**. If a statement has a mistake, click the line and column under the message to go there.

- You see the first 10,000 rows, and 64 MB of text at most. A single value is cut at 256 KB. A line above the rows says so.
- `begin`, `commit` and `rollback` are refused, because Kairo does that part itself. So is `copy` in PostgreSQL.
- Select cells with the mouse or the arrow keys, and copy them with <kbd data-key="copy">⌘C</kbd>. They paste into a spreadsheet as columns.

> [!NOTE]
> The text in the editor stays with the tab: it is there again at the next start, and when you bring back a tab you closed. After a restart,
> a text with a password in it, or one over 200,000 characters, is gone. Save a query you want to keep.

If the connection is lost, the rows stay on the screen. **Reconnect**, for a SQLite file **Open Again**, connects again. No statement is run
again by itself. If the connection went while a change was being saved, the change may be done or not: look before you run it again.

---

<!-- topic: databases.changes -->
## Change data

A new tab is **Read-only**: the database itself refuses to change anything. Click **Unlock…** and confirm. The tab then says
**Can change data**, until you click **Lock**, close it or connect again. **Lock** rolls back a change that waits for **Commit**, without a
question.

> [!WARNING]
> At first a change is saved as soon as the statement has run, and there is no Undo. The question at **Unlock…** says whether this database
> is one of those, or one where you are asked for **Commit**.

Read-only protects you from mistakes. In PostgreSQL it does not stop a function that acts on the server itself, such as
`pg_terminate_backend`.

<!-- topic: databases.commit -->
### Be asked for Commit

A change waits for your answer in two cases:

- The database is in a folder of the host list with **Warn in the title bar** turned on.
- You opened a SQLite file by itself, from **Files**.

To turn this on for a database:

1. Right-click the database in the list, choose **Move to Folder** and a folder. **+** › **New Folder…** makes one.
2. Right-click the folder, choose **Folder Settings…** and turn on **Warn in the title bar**.

A line then says how many rows changed, with **Commit** and **Roll Back**.

Without an answer the change is rolled back, after 60 seconds in PostgreSQL and 15 seconds in SQLite. The time is short because the change
holds locks, and others may have to wait for it. In the meantime the tab runs nothing else. So look before you run the change: run a
`select` with the same `where`, and export the rows if you may want them back. After **Commit** there is no way back.

If you close the tab or the window, or quit, while a change waits, Kairo asks first. If you go on, the change is rolled back.

<!-- topic: databases.outside -->
### Statements that cannot be rolled back

A few statements, such as `vacuum`, cannot run in a transaction. In an unlocked tab Kairo asks **Run it outside a transaction?** before it
runs one. What it does is saved at once, also where changes wait for **Commit**.

---

<!-- topic: databases.queries -->
## Saved queries

Click <i data-icon="save"></i> **Save as a query**. The dialog has a **Name** and:

- **Applies to:** this database, its folder, all of its kind, or every database.
- **Shortcut:** keys that load it.
- **Short word:** type it in the editor and press <kbd>Tab</kbd> to replace it with the query.
- **Show on the bar under the results** gives it a button there.
- **Run when chosen:** its shortcut and its button run it at once, reading only.

**Queries** opens the list on the right. A click loads a query into the editor and runs nothing. It takes the place of the text that is
there, and Undo brings that back. To run a query directly, use the button <i data-icon="play"></i> **Run it now, read-only** on its line. As
the name says, it only reads then, even in a tab that can change data.

<!-- topic: databases.values -->
### Ask for a value

Write `{{ask:…}}` where a value goes:

```sql
select id, status from orders where customer_id = {{ask:Customer id}};
```

A field with that name appears above the rows. Fill it in, then run the statement. While it is empty, nothing runs and the cursor goes
there. **NULL** stands for no value.

Do not put quotes around `{{ask:…}}`: the value is sent apart from the SQL. Values are not saved, and not in the history.

---

<!-- topic: databases.history -->
## History

<i data-icon="rotate-ccw-clock"></i> **History** lists the last 500 statements of this host or file. A click puts one into the editor and
does not run it. **Clear History…** deletes them all.

The history keeps the SQL, when it ran, and how many rows it gave. It never keeps the rows. It leaves out:

- statements with the word `password`
- statements with a login in an address
- statements longer than 100,000 characters

Anything else you write into the SQL is kept: use `{{ask:…}}` for a value that should not be.

To turn it off for a host, open **Details and Settings…**, click **Edit…** and turn off **Keep a query history on this computer**. What was
kept before stays until you click **Clear History…**. A file you opened by itself always has one.

---

<!-- topic: databases.export -->
## Export

<i data-icon="download"></i> **Export…** writes a CSV or JSON file.

- **From a query,** Kairo runs it again, reading only, and writes all its rows, not just the 10,000 you see.
- **From a table,** it writes all the rows that pass the filter.

In CSV, no value is an empty field and an empty text is `""`. With a single column, both are `""`. If you stop the export, no file is
written.

---

## What’s next

- [11-ssh-hosts.md](11-ssh-hosts.md#hosts.folders): folders and their warning
- [12-remote-files.md](12-remote-files.md#remote-files.overview): fetch a SQLite file from a host
- [07-tables.md](07-tables.md#tables.overview): read the CSV file you exported
