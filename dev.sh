#!/bin/sh
set -e
cd "$(dirname "$0")"
. "$HOME/.cargo/env"
./ui/node_modules/.bin/tauri dev
