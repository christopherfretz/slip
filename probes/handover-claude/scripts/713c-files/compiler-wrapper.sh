#!/bin/bash
# Used as `g++-13` and, with the other name on the exec line, as `gcc-13`: runs the compiler as the build does, without the
# word added to the database for the front end and with the option taken out of it.
[ "$1" = --version ] && exec /usr/bin/g++-13 --version
a=(); for w in "$@"; do case "$w" in --gcc-install-dir=*) ;; *) a+=("$w");; esac; done
exec /usr/bin/g++-13 "${a[@]}" -fno-lifetime-dse
