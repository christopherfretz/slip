#!/bin/sh
{ printf 'WRAP cwd=%s argc=%s\n' "$PWD" "$#"; for a in "$@"; do printf '  [%s]\n' "$a"; done; } >> "$WRAPLOG"
shift
exec "$@"
