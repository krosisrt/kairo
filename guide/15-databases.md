---
title: "Databases"
description: "Look into SQLite files and PostgreSQL servers, see how tables point to each other, run and save queries, change data safely"
order: 15
reviewed: 1.14.0 0fb6224f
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

- **Link:** paste a link that starts with `jdbc:postgresql:` or `postgres://`, such as `jdbc:postgresql://db.example.com:5432/shop?user=app`,
  and Kairo fills in the fields below.
- **Connect through:** an ssh host that can reach the database, or **Directly**. With an ssh host you need no tunnel, and nothing listens on
  your computer. **Server** is then the address as that host sees it, often `localhost`.
- **Database:** if you leave it empty, it is the one with the name of the user.
- **Password:** kept in the keychain. If you leave it empty, you are asked when it connects.
- **Encryption (TLS):** see below.

A link can hold a password, so its field is empty again after that. The password goes to **Password**, and to the keychain when you add the
host. Under the field you see what Kairo did not use, such as `currentSchema`. If you edit a host and the link names another server,
**Save** makes Kairo forget the password it kept for the first one.

| Choice | What it does | Set at first |
| --- | --- | --- |
| **Required** | Always encrypted, and the certificate of the server is checked | for a direct connection |
| **When offered** | Encrypted if the server can. The certificate is not checked | through an ssh host |
| **Off** | Not encrypted by the database. Through an ssh host, ssh still protects the way to that host | |

> [!WARNING]
> Without an ssh host, **Off** sends your password, your queries and the rows so that anyone on the network can read them. **When offered**
> does the same if the server has no encryption, and does not check who answers.

With **Required**, if your system does not trust the certificate, Kairo shows its fingerprint and asks. **Test** only tries what you typed.

---

<!-- topic: databases.tables -->
## Look at tables

The tables and views are on the left. <i data-icon="panel-left"></i> **Tables and views** hides them. **Find a table…** looks in every
schema. For PostgreSQL the list also shows about how many rows a table has, as the server estimates it.

Click a table. The buttons at the top choose what you see. The chosen one also shows its name:

- <i data-icon="rows-3"></i> **Rows** shows 500 rows at a time.
- <i data-icon="columns-3"></i> **Structure** shows the columns, indexes and constraints. For a view it shows its query.
- <i data-icon="workflow"></i> **Relations** draws how the tables point to each other: see [below](15-databases.md#databases.relations).
- <i data-icon="square-terminal"></i> **Query** goes back to the editor. Your text and its results are still there.

To see only some rows, type a condition in the filter, as after `where` in SQL, and press <kbd>⏎</kbd>:

```sql
status = 'waiting' and total > 100
```

Rows come in the order of the primary key; **Lowest first** turns it around. A PostgreSQL table without a key has no fixed order, so the
next page can repeat or miss a row. You cannot edit rows in the grid. To change data, write SQL.

**Sort and filter by a column,** in a table or in the result of a `select`: click its name to sort. A second click turns the order around, a
third one ends it. <i data-icon="funnel"></i> **Filter this column** takes a text, a range or values to tick; then click **Apply**. Each
time the database runs the query again, reading only, over all its rows, not just those you see.

<!-- topic: databases.record -->
### See one row by itself

Click <i data-icon="panel-right"></i> **Record**: beside the rows you see the selected row, a column under the other, with up to 20,000
characters of each value, and JSON spread over lines. **Copy** takes a longer value whole. The record follows the selection, and its arrows
go to the row before and the next. It works for the result of a query too. In a table, `PK` and `FK` mark the keys. Click the name of a
table beside an `FK` to see the row it points to. Drag the edge to change the width.

---

<!-- topic: databases.relations -->
## See how tables point to each other

**Relations** draws the foreign keys of the database: a box for each table, and a line from each foreign key to its column there.

- **Around** a table shows that table, the tables it points to and those that point to it. Click another table, in the drawing or in the
  list, to see what is around that one.
- **Schema** shows every table that has a relation, at most the 60 with the most. A line above says how many tables have none.
- **Keys only** shows the columns of the keys: `PK` is the primary key, `FK` a foreign key. **All columns** shows the others too.
- A key that points to its own table is a loop at the box, with the names of its columns.

The end of a line says how many rows there can be: a fork for many, bars for one, a circle where there may be none.

The drawing leaves out what would make it too large to read. It has 60 tables at most, also around one table. A table with many columns
ends with the number of those that are not shown, and a long name ends in “…”. If there are still too many foreign keys, Kairo says so and
draws nothing: with **Schema** chosen, click a table in the list to see what is around it.

<i data-icon="zoom-out"></i> **Smaller**, <i data-icon="scan"></i> **Fit the view** and <i data-icon="zoom-in"></i> **Larger** change the
size. So does the wheel while you hold <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>.

<i data-icon="download"></i> **Export…** writes the drawing as a note with the diagram in it, as PNG or as SVG. The note is Markdown,
with the diagram as PlantUML text: its preview draws it, and you can edit it.

If a database declares no foreign keys, there is nothing to draw. Kairo does not guess relations from the names of columns.

---

<!-- topic: databases.sql -->
## Run SQL

Write in the editor. Each query has its own <i data-icon="play"></i> **Run** button beside its first line, and a click runs that one.
Move the pointer over one of several queries, and <i data-icon="save"></i> **Save** beside **Run** saves that one by itself.
<kbd>⌘⏎</kbd>, on Linux <kbd>Ctrl+⏎</kbd>, runs the query the cursor is in, or the text you selected. One query runs at a time.

While you type, Kairo offers the names of tables and columns. <kbd>Tab</kbd> takes one. If a query has a mistake, click the line and column
under the message to go there. While a query runs, **Stop** takes the place of its button.

<!-- topic: databases.results -->
### Each query keeps its result

With several queries in the editor, each result has a tab above the rows, named by the lines of its query. A click shows the result. A
result stays until its query runs again or you close it. A database tab holds 10 results at most, fewer if they are very large. Then the
oldest closes for the next one, but not the one you are looking at.

- If you edit a query, its result says **older text**. If you delete one, its result stays under the first words of the query.
- You see the first 10,000 rows, and 64 MB of text at most. A single value is cut at 256 KB. A line above the rows says so.
- Select cells with the mouse or the arrow keys, and copy them with <kbd data-key="copy">⌘C</kbd>. They paste into a spreadsheet as columns.

`begin`, `commit` and `rollback` are refused, because Kairo does that part itself. So is `copy` in PostgreSQL.

<!-- topic: databases.kept -->
### What Kairo keeps of your text

The text in the editor stays with the tab: it is there again at the next start, and when you bring back a tab you closed.

Kairo does not write a text to its files if it may hold a password, a token or a key, or if it has more than 200,000 characters. The line at
the top then says **Not kept**, and the text is gone after a restart. Write `{{ask:Name}}` in the place of the secret, and Kairo asks for it.
Or save the query: its file has the text as you wrote it, also a secret in it. Kairo does not save a query of more than 256 KB.

> [!WARNING]
> Kairo knows a secret by the words beside it, such as `password` or `api_key`, and by its form. It cannot know a short one with nothing
> beside it.

If the connection is lost, the rows stay. <i data-icon="plug-zap"></i> **Reconnect** beside the name, or in the tab's menu, connects again,
also when a query hangs. For a SQLite file it is **Open Again**. It asks first if a change or an export would be lost. No statement runs
again by itself. A change that was being saved may be done or not: look before you repeat it.

---

<!-- topic: databases.changes -->
## Change data

A new tab is **Read-only**: the database itself refuses to change anything. Click <i data-icon="lock"></i> **Unlock…** and confirm. The
padlock is then open, and the status bar says **Can change data**, until you click **Lock**, close the tab or connect again. **Lock** rolls
back a change that waits for **Commit**, without a question.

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

Click <i data-icon="save"></i> **Save as a query** or press <kbd data-key="save">⌘S</kbd>. The dialog has a **Name** and:

- **Description:** a line that the Library shows.
- **Applies to:** this database, its folder, all of its kind, or every database.
- **Keys:** a shortcut that chooses it.
- **Look:** an icon and a colour, for the Library and the bar.
- **Short word:** type it in the editor and press <kbd>Tab</kbd> to replace it with the query.
- **Show on the bar under the results** gives it a button there. **Settings** › **Library** › **Bar shows** says whether the buttons have
  the icon, the name or both.
- **Run when chosen:** a click in the Library, its shortcut and its button run it at once, reading only.

<i data-icon="zap"></i> **Query bar** in the title bar shows or hides that bar in all databases. Until you click it, the bar is there once
one of your queries is on it. <i data-icon="library"></i> **Library** at its right end, or the command **Library**, opens the list on the
right: your saved queries, those for this database first, and your macros. A click puts a query in the editor. One with
**Run when chosen** also runs, unless it has more than one statement: then you run each from the editor.

If there is text in the editor, the query goes below it, after an empty line, with its name and description as a comment. Undo takes it out
again. In the Library each query also has:

- <i data-icon="play"></i> **Run it now, read-only:** it only reads then, even in a tab that can change data.
- <i data-icon="keyboard"></i> **Put it in the editor:** it does not run, also with **Run when chosen**.
- <i data-icon="pencil"></i> **Edit in Settings › Library**, where you can change everything about it, and export it to a file.
- <i data-icon="trash"></i> **Delete…**

With <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>, a click opens the query in a new tab.

**Import…** in **Settings** › **Library** reads a query that someone gave you. If it has **Run when chosen**, a click runs it: read it first.

<!-- topic: databases.values -->
### Ask for a value

Write `{{ask:…}}` where a value goes:

```sql
select id, status from orders where customer_id = {{ask:Customer id}};
```

A field with that name appears above the rows. Fill it in, then run the statement. While it is empty, nothing runs and the cursor goes
there. **NULL** stands for no value.

**With a default:** write it after the name and a second colon, between backticks. The field shows it in grey, and an empty field
stands for it. What you type takes its place.

```sql
select id, total from orders
where status = {{ask:Status:`open`}} and made >= {{ask:From:`2026-12-01 00:00`}};

select id from events where data @> {{ask:Data:`{"kind": "login", "ok": true}`}};
```

- Everything between the backticks is taken as you write it: quotes, colons, braces and backslashes need nothing in front of them.
- It has to be on one line, and ends at the first backtick with `}}` right after it.
- Without the backticks there is no default: `{{ask:From 10:30}}` is a field with the name “From 10:30”.

Do not put quotes around `{{ask:…}}`: the value is sent apart from the SQL. What you type into a field is not saved, and not in the
history. A default is part of the SQL, so it is kept with it: do not write a password or a token there.

---

<!-- topic: databases.history -->
## History

<i data-icon="rotate-ccw-clock"></i> **History** lists the last 500 statements of this host or file. A click puts one into the editor,
below what is there, and does not run it. **Clear History…** deletes them all.

The history keeps the SQL, when it ran, and how many rows it gave. It never keeps the rows. It leaves out:

- statements that may hold a password, a token or a key, as [above](15-databases.md#databases.kept)
- statements longer than 100,000 characters

Anything else you write into the SQL is kept: use `{{ask:…}}` for a value that should not be.

To turn it off for a host, right-click it, choose **Edit…** and turn off **Keep a query history on this computer**. What was kept before
stays until you click **Clear History…**. A file you opened by itself always has one.

---

<!-- topic: databases.export -->
## Export

<i data-icon="download"></i> **Export…** writes the rows to a CSV or JSON file.

- **From a query,** Kairo runs it again, reading only, and writes all its rows, not just the 10,000 you see, sorted and filtered as shown.
- **From a table,** it writes all the rows that pass the filters.
- **From Relations,** it writes [the drawing](15-databases.md#databases.relations).

In CSV, no value is an empty field and an empty text is `""`. With a single column, both are `""`. If you stop the export, no file is
written.

---

## What’s next

- [11-ssh-hosts.md](11-ssh-hosts.md#hosts.folders): folders and their warning
- [12-remote-files.md](12-remote-files.md#remote-files.overview): fetch a SQLite file from a host
- [07-tables.md](07-tables.md#tables.overview): read the CSV file you exported
