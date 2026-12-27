# usage: mutint.sh <mutants...>  -> integration results
o=$BUILD/results/558-r5; cd $BUILD/wt/558/crates/slip_cli
. $ENV_FILE
for n in "$@"; do
  echo "$n: $(ZZ_MUT=$n timeout 900 $o/bin-migrate wp558 --test-threads 6 2>&1 | sed -n 's/^test \(.*\) \.\.\. FAILED.*/\1/p' | sed 's/.*:://' | tr '\n' ' ')"
done
