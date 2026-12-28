---
title: "Tables"
description: "CSV, JSON and Excel files as tables: sort, filter, group, and change a CSV cell by cell"
order: 7
reviewed: 1.12.0 9a6983e2
---

<!-- topic: tables.overview -->
# Tables

Kairo shows files with rows as a table that you can sort, filter and total. The file stays as it is while you look around in it.

| Kind of file | How it opens | Can you change it in the table? |
| --- | --- | --- |
| `.csv`, `.tsv` | As text, with a table beside it if you want one | Yes |
| `.jsonl`, `.ndjson` | As text, with a table beside it if you want one | No, change the text |
| `.json` that is a list of objects | As text, with a table beside it if you want one | No, change the text |
| `.xlsx`, `.xlsm` | As a table | No |

This page is about files. For the tables of a database, see [15-databases.md](15-databases.md).

---

<!-- topic: tables.open -->
## Open a table

Open the file, then click <i data-icon="eye"></i> **Open preview in another pane** in the toolbar of the document. The tab's menu has the
same as **Open Preview** and **Open Preview to the Side**. An Excel file needs none of this.

You can go from one to the other:

- In the text, right-click a line and choose **Show Row in Table**.
- In the table, right-click a row and choose **Go to Line … in the Text**.

### What becomes a column

- **CSV:** Kairo finds out by itself which character separates the cells. The first row gives the columns their names, unless it has a
  number or a date in it. If the guess is wrong, right-click a column's name and choose **First Row Is a Header**. Columns without a name
  are called A, B, C.
- **JSON:** each object is a row. An object inside an object becomes columns such as `db.host`. A list inside an object is one cell with its
  text.
- **JSON lines:** each line is a row. A line that is no JSON is in the column `value`.

A column counts as numbers or as dates only when all its values are. `007` and `1,234` are text. Dates have to be written like `2026-03-01`:
others, such as `03/01/2026`, are sorted as text. Empty cells and words such as `null` or `n/a` do not matter.

> [!NOTE]
> Of a file over 8 MB you see the first 8 MB, and you cannot change it. The line below the table then says **First 8 MB only**: totals and
> filters cover only that part. A `.json` list over 8 MB is not shown as a table at all.

---

<!-- topic: tables.rows -->
## Sort, filter and group

**To sort,** click a column's name. A second click turns the order around, a third one ends it. Empty cells are always last.

**To filter,** click <i data-icon="funnel"></i> **Filter this column** beside the name:

- In a column of text, type in **Contains…**, or take the tick off the values you do not want. **None** takes off all, so that you can pick
  a few. The list shows at most 200 values.
- In a column of numbers or dates, give the lowest and the highest. A column with at most 30 different values lists them too.

For one value, right-click a cell and choose **Filter by This Value** or **Exclude This Value**.

Each filter stands above the table with a × to remove it. **Clear all** removes the filters and groups and shows hidden columns again. The
order of the rows stays.

**To group,** click <i data-icon="sigma"></i> **Group rows by a column, find duplicates** in the toolbar and choose a column under
**Group By**. You get one line for each value, with the number of rows, and the sum and average of the columns with numbers. Double-click a
line to see its rows.

**To find duplicates,** choose **Find Duplicate Rows** in the same menu, or **Find Duplicate Values** in the menu of a column. Rows are
compared by the columns you see, so hide a column that should not count.

**To find a word,** press <kbd data-key="find">⌘F</kbd>. **Only matching rows** hides the others. There is no replace in a table.

### Columns

<i data-icon="columns-3"></i> **Columns: show, hide, keep in place** lists all columns. Untick one to hide it.
**Keep First Column in Place** holds it while you scroll sideways. In the menu of a column's name, **Keep in Place up to Here** holds more
of them.

Drag the edge of a column's name to change its width. A double click there fits it to its content.

Sorting, filters, groups, widths and hidden columns stay with the tab.

---

<!-- topic: tables.select -->
## Read, select and copy

Drag over cells to select them, or click a line number for the whole row. The line below the table shows **Count**, and for numbers **Sum**,
**Average**, **Lowest** and **Highest**.

| Key | What it does |
| --- | --- |
| <kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd> | Goes to the next cell; with <kbd>⇧</kbd> it selects |
| <kbd>⌘</kbd>, on Linux <kbd>Ctrl</kbd>, and an arrow | Goes to the end of the row or column |
| <kbd data-key="selectAll">⌘A</kbd> | Selects everything |
| <kbd>Space</kbd> | Shows the row as a card, one line for each column |

The card is for rows that are too wide to read. <i data-icon="rows-3"></i> **Show the selected row as a card (Space)** opens it too.

<kbd data-key="copy">⌘C</kbd> copies the cells in the form that a spreadsheet takes. **Copy As** below the table gives you
**Cells for a Spreadsheet**, **CSV**, **Markdown Table** or **JSON**.

When a filter hides rows, **Save Rows As…** below the table saves the rows and columns you see, in the order you see, as a new CSV file, or
as a TSV file if the table is one. With groups the button is **Save Groups As…** If it is not there, more than one cell is selected: click a
single one.

---

<!-- topic: tables.edit -->
## Change a CSV file

1. Double-click a cell, or select it and press <kbd>⏎</kbd> or <kbd>F2</kbd>.
2. Type the new value.
3. Press <kbd>⏎</kbd> to go on to the cell below, or <kbd>⇥</kbd> to the cell on the right. <kbd>Esc</kbd> leaves the cell as it was.
4. Press <kbd data-key="save">⌘S</kbd> to save the file.

For a new line inside a cell press <kbd>⇧⏎</kbd>. <kbd>⌫</kbd> empties the selected cells.

**Rows:** <i data-icon="plus"></i> **Row** below the table adds one under the selected row, or at the end. The menu of a cell has
**Add Row Below**, **Duplicate Row** and **Delete Row**.

**To go back,** press <kbd data-key="undo">⌘Z</kbd>. The table keeps 200 steps, until the text is changed elsewhere.

Only the cells you change are written again. The rest of the file keeps its quotes and spaces.

While you edit, rows stay where they are, even if they no longer fit the filter or the order. **Reapply** above the table sorts and filters
again.

You cannot change cells while the rows are grouped, while Kairo follows the file, or when the file is read-only. A CSV file that is not in
UTF-8, as Excel often saves it, is read-only too: in Excel, save it as **CSV UTF-8**.

### Uneven rows

If some rows have more or fewer cells than the header, the line below the table counts them as **uneven rows**. Click it to see only those.

---

<!-- topic: tables.excel -->
## Excel files

Kairo reads `.xlsx` and `.xlsm` files and never changes them. The older `.xls` is not supported.

- **Sheets** are at the bottom. Click one, or press <kbd>Ctrl+Page Down</kbd> and <kbd>Ctrl+Page Up</kbd>. Each sheet keeps its own order
  and filters. If some are hidden in Excel, a button there counts them and lists all sheets.
- **Numbers** look as in Excel, dates always like `2026-03-01`. Select one cell to see its **Formula**, or the exact **Value**, below the
  table.
- **Hidden rows** are left out, and a mark above the table counts them. **Show** brings them back. Hidden columns start hidden too.
- **A title above the header?** Right-click the row with the names of the columns and choose **Use This Row as Header**.
- **When the file is saved in Excel,** the table shows the new content.

Sorting, filters, groups, copying and **Save Rows As…** work as above. What you copy or save is the plain value: `0.25` where the sheet
shows `25%`.

### What does not open

- A file with a password.
- A file over 512 MB, or one that needs more than 2 GB when unpacked.
- Charts that have a sheet of their own: the sheet is left out.

Of a sheet with more than 5 million cells, or more than 256 MB of text, you see the beginning, and **First part only** stands below the
table. A formula that Excel has never calculated shows its own text, because Kairo does not calculate.

---

## What’s next

- [05-markdown-and-diagrams.md](05-markdown-and-diagrams.md): a table inside a note
- [09-tools.md](09-tools.md): turn CSV into JSON or into a Markdown table
- [15-databases.md](15-databases.md): tables that live in SQLite or PostgreSQL
