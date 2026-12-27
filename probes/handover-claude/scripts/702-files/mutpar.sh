# mutants of WP-702 side by side: mutpar.sh; per mutant the tests that can kill it, then the whole set if none does
S=$BUILD/702-scratch; . $ENV_FILE; cd $BUILD/wt/702/crates/slip_cli
export S
one() { m=$1; shift; l=$S/par-$m.log; export RUST_TEST_THREADS=6
 SLIP_MUT=$m nice -n 5 $S/mrmut2 "$@" > $l 2>&1; echo "rc $?" >> $l
 if grep -q "^test result: ok" $l && [ $m != none ]; then RUST_TEST_THREADS=16 SLIP_MUT=$m nice -n 5 $S/mrmut2 wp702 wp636 wp584 wp610 > $S/par-$m-all.log 2>&1; echo "rc $?" >> $S/par-$m-all.log; fi
 echo "$m $(date +%H:%M:%S) $(grep -h '^test result' $l $S/par-$m-all.log 2>/dev/null | cut -c1-60 | tr '\n' ' ')" >> $S/mutpar.out; }
export -f one
rm -f $S/mutpar.out
K=$S/mutpar.list
xargs -P 5 -L 1 bash -c 'one "$@"' _ < $K
echo done >> $S/mutpar.out
