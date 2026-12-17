# PostgreSQL's regular expression engine, for the Regex Checker

The `backend/` and `include/regex/` files are PostgreSQL 18.7's regex engine (Henry Spencer's
"Advanced Regular Expressions", via Tcl), copied unchanged from tag `REL_18_7`:
`src/backend/regex/*.c` and `src/include/regex/{regex,regguts,regerrs}.h`.
Licence: `COPYRIGHT` (PostgreSQL and Henry Spencer / Tcl terms, all permissive).

Replaced by Kairo, because they reach into the database server:

- `include/regex/regcustom.h`: memory from malloc, a time limit instead of query cancel, a stack
  check instead of the server's, no `postgres.h`.
- `include/mb/pg_wchar.h`: just the types the engine needs.
- `backend/regc_pg_locale.c`: character classes and case by Unicode (as a UTF-8 database with an
  ICU or builtin collation would have them), supplied by Rust (`kairo_uc_*` in `../postgres.rs`).

`kairo_pg.c` is the small C entry point Rust calls.
