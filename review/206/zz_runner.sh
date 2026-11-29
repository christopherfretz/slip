#!/usr/bin/env bash
# Reviewer probe runner: records cwd/argv/env of each test binary, then lists
# its tests (instead of running them) under scripts/capped-run.sh.
case "$(basename "$1")" in
  xtask | xtask-*) exec "$@" ;;
esac
exe="$1"; shift
b="$(basename "$exe")"
d="$ZZ_LOG/$ZZ_MODE"; mkdir -p "$d"
{ echo "cwd=$PWD"; echo "argv=$*"; env | LC_ALL=C sort; } > "$d/$b.env"
/Volumes/AgentWork/slip-helper/scripts/capped-run.sh "$exe" --list > "$d/$b.list" 2>&1
rc=$?
/Volumes/AgentWork/slip-helper/scripts/capped-run.sh "$exe" --list --ignored > "$d/$b.ign" 2>&1
exit $rc
