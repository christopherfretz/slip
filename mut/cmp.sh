#!/bin/bash
M=/Volumes/AgentWork/slip-helper/.build/review-209/mut
for m in "$@"; do
  echo "== $m"
  echo " shipped killers: $(grep -v zz_ $M/$m.dirs | sed 's#rules/##; s#: \[.*##' | tr '\n' ' ')"
  echo " zz newly failing: $(comm -13 $M/BASE.dirs $M/$m.dirs | grep zz_ | sed 's#rules/existing/zz_r209_##; s#: \[.*##' | tr '\n' ' ')"
  echo " zz no longer failing (BASE differ -> now equal): $(comm -23 $M/BASE.dirs $M/$m.dirs | sed 's#rules/existing/zz_r209_##; s#: \[.*##' | tr '\n' ' ')"
done
