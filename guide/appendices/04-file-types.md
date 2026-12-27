---
title: "File types"
description: "The files Kairo lists, what it opens them as, and the languages it colours"
order: 104
reviewed: 1.9.1 cfe9e124
---

<!-- topic: reference.file-types -->
# File types

Kairo goes by the ending of a name. Capital letters in it do not count: `NOTES.MD` is a Markdown note too. To add a type or take one off,
see [17-make-it-yours.md](../17-make-it-yours.md#settings.file-types).

---

<!-- topic: reference.file-types.listed -->
## The types that Kairo starts with

| Ending | What it opens as |
| --- | --- |
| `md` | Text, with a preview: [05-markdown-and-diagrams.md](../05-markdown-and-diagrams.md#markdown.preview) |
| `txt` | Text |
| `log` | Text, with the button to follow it: [06-logs-and-highlighting.md](../06-logs-and-highlighting.md#logs.follow) |
| `json` | Text. The preview is a table when the file holds a list of objects |
| `jsonl`, `ndjson` | Text, with a table as the preview |
| `csv`, `tsv` | Text, with a table as the preview: [07-tables.md](../07-tables.md#tables.overview) |
| `yaml`, `yml`, `conf`, `ini` | Text |
| `xlsx`, `xlsm` | A table, to read only: [07-tables.md](../07-tables.md#tables.excel) |
| `db`, `sqlite`, `sqlite3`, `db3` | A database: [15-databases.md](../15-databases.md#databases.overview) |
| `mmd`, `mermaid` | Text, with the diagram as the preview |
| `puml`, `plantuml`, `iuml` | Text, with the diagram as the preview |

Files ending in `pu` and `wsd` have a PlantUML preview too, but Kairo lists them only when you add these types.

---

<!-- topic: reference.file-types.name-only -->
## Files listed by name only

You can find these by their name and open them. Their text is not in the index:

- **SQLite databases.** One that only has the ending, and is not a SQLite file, is not listed at all.
- **Files that usually hold secrets:** `.env`, names that start with `.env.` or end in `.env`, `.netrc`, `.pgpass`, `.git-credentials`,
  `.npmrc`, `.pypirc`, `id_rsa`, `id_dsa`, `id_ecdsa`, `id_ed25519`, and the endings `pem`, `key`, `p12`, `pfx`, `jks` and `keystore`. The
  templates `.env.example`, `.env.sample`, `.env.template` and `.env.dist` are indexed like other files, and so are `example.env` and the
  like.
- **Large files,** over 10 MB, except Excel files: [04-finding-things.md](../04-finding-things.md#search.large-files).

Kairo lists a file with secrets under the same rules as any other: its type has to be in the list, and a hidden one shows only with
**Show hidden files**. A key such as `id_rsa` has no extension: it is listed only with **Index files with no extension**.

---

<!-- topic: reference.file-types.left-out -->
## Files left out

- **Files with no extension,** such as `Makefile`, until you turn on **Index files with no extension**.
- **Hidden files,** until you turn on **Show hidden files**. Then `.env` files, and hidden files with no other dot in their name, are listed
  whatever their type.
- **Files that are not text,** except Excel files and SQLite databases. Text in UTF-16 counts as not text.
- **Links to other files and folders.** Add the real folder instead.
- **What a file named `.ignore` lists,** in its folder and below.
- **The small files that Excel makes** while a workbook is open. Their names start with `~$`.
- **These folders,** always: `.git`, `.svn`, `.hg`, `node_modules`, `vendor`, `Pods`, `target`, `build`, `dist`, `.next`, `.nuxt`,
  `.gradle`, `.output`, `__pycache__`, `.venv`, `venv`, `.mypy_cache`, `.pytest_cache`, `.cache`, `.idea`.
- **What you leave out yourself** in **Settings** › **Paths & files**.

---

<!-- topic: reference.file-types.languages -->
## Languages with colours

| Language | Endings |
| --- | --- |
| C | `c`, `h` |
| C++ | `cpp`, `cc`, `cxx` |
| C# | `cs` |
| CSS, SCSS | `css`, `scss` |
| Go | `go` |
| HTML | `html`, `htm` |
| INI | `ini`, `properties`, and `.env`, `.gitconfig`, `.editorconfig` |
| Java | `java` |
| JavaScript | `js`, `mjs`, `cjs`, `jsx` |
| JSON | `json`, `jsonc`, `jsonl`, `ndjson` |
| Kotlin | `kt` |
| Markdown | `md` |
| PHP | `php` |
| Python | `py` |
| Ruby | `rb` |
| Rust | `rs` |
| Shell | `sh`, `bash`, `zsh`, and `Dockerfile`, `Makefile`, `.bashrc`, `.zshrc`, `.profile` |
| SQL | `sql` |
| Swift | `swift` |
| TOML | `toml` |
| TypeScript | `ts`, `tsx` |
| XML | `xml`, `svg` |
| YAML | `yaml`, `yml` |

For any other name Kairo looks at the start of the text. It can tell a script by its first line, and XML, HTML, JSON, YAML, TOML and INI by
their form. If it is not sure, the text stays plain. A settings file that ends in `conf` often gets its colours this way.

In a block of code in a note, write the name of the language after the three signs: `python`, `bash`, `sql`. These names work too: `shell`,
`console`, `dockerfile`, `makefile`, `golang`, `c++`, `c#`, `conf`, `diff`, `patch`, `postgresql`, `mysql` and `psql`.
