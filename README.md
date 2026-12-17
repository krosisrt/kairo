# Kairo

A notes and log viewer for macOS and Linux. Kairo indexes the folders you give it and searches
them as you type: notes, Markdown, logs, configuration files.

- Search across every indexed folder, and Find & Replace across files.
- Previews for Markdown, Mermaid and PlantUML diagrams, and Marp slides.
- A Regex Checker that runs one pattern in several engines: Rust, JavaScript, PCRE2, Python, Go,
  Java, .NET, Perl, PostgreSQL and grep.
- Tools for the selected text: JSON and YAML, dates and time zones, IP addresses and ranges.
- Run Selection in Terminal, for the commands kept in your notes.

## Install

Download the `.dmg` from the [latest release](https://github.com/krosisrt/kairo/releases/latest)
(Apple silicon, macOS 11 or later), open it and drag Kairo to Applications. It is signed with a
Developer ID and notarised by Apple, so it opens without a warning. The `.sha256` beside it is
its SHA-256 sum; the `.manifest.json` records the build, the signature and the notarisation.

## Build from source

Rust (1.94 or later), Node.js 20 or later, and for the Regex Checker's Java and .NET engines
GraalVM for JDK 21 (`native-image`) and the .NET 10 SDK: those two engines are small native
helpers the app bundles, so they are built first.

```sh
scripts/build-regex-helpers.sh            # the helpers, into src-tauri/binaries/
cd ui && npm ci && cd ..
./dev.sh                                  # a development build that reloads as you edit
ui/node_modules/.bin/tauri build          # a release build in target/release/bundle/
```

## Licence

No licence has been chosen yet: all rights are reserved.
