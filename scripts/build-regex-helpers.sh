#!/usr/bin/env bash
# Builds the Regex Checker's Java and .NET helpers as native programs, so a
# Kairo user needs neither Java nor .NET installed. Run on the build Mac
# before `tauri build` (and before `tauri dev`): Tauri bundles them from
# src-tauri/binaries (see src-tauri/tauri.macos.conf.json).
#
# Needs: GraalVM for JDK 21+ (native-image on PATH, or GRAALVM_HOME), and the
# .NET 10 SDK (dotnet). Both are build-time only.
set -euo pipefail
cd "$(dirname "$0")/.."
triple=$(rustc -vV | sed -n 's/^host: //p')
case "$triple" in
  aarch64-apple-darwin) rid=osx-arm64 ;;
  x86_64-apple-darwin) rid=osx-x64 ;;
  x86_64-unknown-linux-gnu) rid=linux-x64 ;;
  aarch64-unknown-linux-gnu) rid=linux-arm64 ;;
  *) echo "unknown target $triple" >&2; exit 1 ;;
esac
out=src-tauri/binaries
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

ni=${GRAALVM_HOME:+$GRAALVM_HOME/bin/}native-image
jc=${GRAALVM_HOME:+$GRAALVM_HOME/bin/}javac
echo "== Java helper ($("$ni" --version | head -1))"
"$jc" -d "$work/java" src/regex_check/drivers/Driver.java
"$ni" -cp "$work/java" --no-fallback -O2 Driver -o "$work/kairo-regex-java"
cp "$work/kairo-regex-java" "$out/kairo-regex-java-$triple"

echo "== .NET helper (SDK $(dotnet --version))"
# The output folder must not be named "dotnet": SDK 10.0.404 then passes `-o`
# on to MSBuild as a bare PublishDir=… and MSBuild sees a second project (MSB1008).
DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 dotnet publish src/regex_check/drivers/dotnet/KairoRegex.csproj \
  -c Release -r "$rid" -o "$work/dotnet-out"
cp "$work/dotnet-out/kairo-regex-dotnet" "$out/kairo-regex-dotnet-$triple"
# The build's own bin/ and obj/ stay next to the project; they're not needed.
rm -rf src/regex_check/drivers/dotnet/bin src/regex_check/drivers/dotnet/obj

ls -la "$out"
echo "Smoke test:"
for h in java dotnet; do
  printf '%s\0%s\0%s\0%s\0%s' 'a(b)c' '' '[$1]' '1' 'xabcx' | "$out/kairo-regex-$h-$triple"
done
