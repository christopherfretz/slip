#!/bin/sh
printf 'USER argv0=%s cwd=%s rest=%s\n' "$0" "$PWD" "$*" >> "$WRAPLOG"
exec "$@"
