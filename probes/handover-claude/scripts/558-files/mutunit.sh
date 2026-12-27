# usage: mutunit.sh <mutants...>  -> unit results, one line per mutant
o=$BUILD/results/558-r5; cd $BUILD/wt/558/crates/slip_cli
. $ENV_FILE
for n in "$@"; do
  f=""
  for b in lib fold kiln; do
    f="$f $(ZZ_MUT=$n timeout 120 $o/bin-$b wp558 --test-threads 4 2>&1 | sed -n 's/^test \(.*\) \.\.\. FAILED.*/\1/p' | sed 's/.*:://' | tr '\n' ' ')"
  done
  if [ $n = 391 ] || [ $n = 392 ]; then f="$f $(ZZ_MUT=$n timeout 120 $o/bin-lib diagnos --test-threads 4 2>&1 | sed -n 's/^test \(.*\) \.\.\. FAILED.*/\1/p' | sed 's/.*:://' | tr '\n' ' ')"; fi
  echo "$n: $f"
done
