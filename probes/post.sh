#!/bin/bash
M=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b/tests/transform/migrate
for c in "$@"; do
  echo "################ $c"
  echo "-- expect: $(cat $M/$c/expect.txt 2>/dev/null)"
  if [ -d $M/$c/post ]; then (cd $M/$c/post && find . -type f | sort | while read f; do echo "== diff ${f#./}"; if [ -f $M/$c/pre/${f#./} ]; then diff -U0 $M/$c/pre/${f#./} $M/$c/post/${f#./} | grep -v -E '^(---|\+\+\+) '; else echo "(new file)"; cat $M/$c/post/${f#./}; fi; done); fi
  echo "-- why:"; cat $M/$c/why.md
  echo "-- spec: $(grep -h '^spec:' $M/$c/test.txt | cut -d: -f2- | tr '\n' ';')"
done
