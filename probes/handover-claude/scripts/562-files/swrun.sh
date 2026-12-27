. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/562 RUST_TEST_THREADS=6; cd $BUILD/wt/562; unset KILN_LLVM_DIR
S=$1
bash $BUILD/heavy.sh cargo test -p xtask --lib --test corpus_migrate --no-run > $S/swbuild.txt 2>&1 || { echo BUILDFAIL; grep -A5 "^error" $S/swbuild.txt; exit 1; }
B=$(grep -o "$BUILD/target/562/debug/deps/[a-z_]*-[0-9a-f]*" $S/swbuild.txt | sort -u)
cd xtask
for m in none rejected-ignored indeterminate-ignored ownership-counts not-checked-counts missing-totals-pass met-ignores slice-met slice-exit tests-met tests-exit no-tests-exit added-totals unedited-refusal-first unedited-rejected; do
  r=""
  for b in $B; do case $b in *corpus_migrate*) f="unedited::";; *) f="corpus::target";; esac
    r="$r $(MU562=$m $b $f 2>&1 | grep -E 'FAILED$|test result' | grep -v 'result: FAILED' | sed 's/ \.\.\. FAILED//;s/test result: \(ok. [0-9]* passed\).*/[\1]/;s/^test //' | tr '\n' ' ')"
  done
  echo "$m: $r"
done
echo SWEND
