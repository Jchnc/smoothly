#!/bin/sh
# Prints the section of a version in CHANGELOG.md, without its heading: tools/notes.sh 1.2.3
# Fails when there is none, so that nothing is released without notes.
notes=$(awk -v v="[$1]" '/^## /{on = index($0, v) == 4; next} /^\[[0-9]/{on = 0} on' "$(dirname "$0")/../CHANGELOG.md")
[ -n "$notes" ] || { echo "CHANGELOG.md has no section for $1" >&2; exit 1; }
printf '%s\n' "$notes" | sed '/./,$!d'
