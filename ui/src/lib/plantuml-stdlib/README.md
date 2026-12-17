# PlantUML standard library bundles

`!include <C4/C4_Context>` and the rest of PlantUML's standard library are not
part of `@plantuml/core`: the engine asks for one bundle per library
(`c4.min.js`, `azure.min.js`, …) when a diagram includes it. Kairo serves the
bundles it ships from its own assets, through `PLANTUML_STDLIB_LOADER` in
`$lib/plantuml`; any other library is refused with a message saying so.

Only C4 is shipped: it is small (180 KB) and common in architecture notes. The
sprite libraries run to megabytes (tupadr3 alone is 20 MB).

| File | Library | Source | SHA-256 |
|---|---|---|---|
| `c4.min.js` | C4-PlantUML 2.14.0, MIT (`C4-PlantUML-LICENSE`) | `https://plantuml.github.io/plantuml/js-plantuml/c4.min.js`, fetched 2026-11-19 | `455ba941efb5b1bed8de33dd2f55db53c7be0de7f86aabe04bcbc3d1024051e7` |

The bundle runs as a script in the app window, so it was checked before it
was added: it only assigns data to `window.PLANTUML_STDLIB*` (no calls besides
`String.split`, no network or DOM access). Check a replacement the same way.

To update: download the same path again, check it, put its hash and the
library version (`PLANTUML_STDLIB_INFO.c4.version` in the file) in this table,
and render the C4 recipes in the PlantUML cheatsheet.
