#!/bin/bash
# Slip clears the caller's environment. Read one absolute compiler path
# from the file beside this copy, including for the --version probe.
set -eu
if ! IFS= read -r compiler < "$0.compiler" || [[ $compiler != /* || ! -x $compiler || $compiler -ef $0 ]]; then
    printf '%s\n' 'Expected an absolute compiler path in the sibling .compiler file' >&2
    exit 2
fi
args=()
for arg in "$@"; do
    case "$arg" in
        --gcc-install-dir=*) ;;
        *) args+=("$arg") ;;
    esac
done
exec "$compiler" "${args[@]}"
