#!/bin/bash
# greet in a comment
NAME="world"
export LIMIT=3

greet() {
  echo "greet $NAME"
}

function greet_all {
  for p in "$@"; do greet "$p"; done
}

greet
