#!/bin/bash
M=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b/tests/transform/migrate
for c in "$@"; do
  echo "################ $c"
  grep -v -E '^(spec):' $M/$c/test.txt | tr '\n' ';'; echo
  [ -f $M/$c/policy.txt ] && { echo "-- policy:"; cat $M/$c/policy.txt; }
  [ -f $M/$c/cdb.json ] && { echo "-- cdb:"; python3 -I -c "import json,sys;[print(' '.join(e['arguments'])) for e in json.load(open(sys.argv[1]))]" $M/$c/cdb.json; }
  (cd $M/$c/pre && find . -type f | sort | while read f; do echo "== ${f#./}"; grep -n '' "$f" | grep -v -E '^[0-9]+:#pragma once$'; done)
done
