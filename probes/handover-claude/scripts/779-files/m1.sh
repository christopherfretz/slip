# after the build bin-m1: named tests first, then the whole engine list
. $ENV_FILE; O=$BUILD/tokdef/bin-m1; L=$BUILD/tokdef/log-m1-migrate_run; mkdir -p $L; export SLIP_REAL=$O/slip SLIP_LOG=$L; cd $BUILD/wt/tokdefc/crates/slip_cli
until grep -q "BUILD DONE" $O/out && grep -q wrap.py /dev/null || [ -s $O/slip ] && [ "$(stat -c %s $BUILD/target/tokdefc2/debug/slip 2>/dev/null || echo 999999)" -lt 100000 ]; do sleep 5; done
T=$(ls $O/migrate_run.*); U=$(ls $O/slip.* | head -1); C=$(ls $O/slip_cli.*)
for u in $U $C; do $u --test-threads=4; done > $O/unit.out 2>&1
$T --test-threads=4 original_text header_included_twice wp610_limit_each > $O/first.out 2>&1; echo "FIRST DONE $?" >> $O/first.out
$T --test-threads=2 --ignored --exact original_text::limit_the_default_budget_ends_a_chain_of_twenty original_text::limit_the_default_budget_ends_a_chain_of_nineteen_with_a_second_reader > $O/long.out 2>&1; echo "LONG DONE $?" >> $O/long.out
$T --list 2>/dev/null | sed -n 's/: test$//p' | sort -u > $O/all.txt
{ cat $BUILD/tokdef/engine-stay.txt | tr ' ' '\n'; grep -E "^(original_text|failed_lookup|friend_first|refused_openings|wp584_compilers|wp631_friend|wp734_block_class)::" $O/all.txt; } | sort -u | grep -Fxf $O/all.txt > $O/list.txt
HEAVY_FIRST=1 bash $BUILD/heavy.sh $T --test-threads=8 --exact $(cat $O/list.txt) > $O/tests.out 2>&1; echo "RUN DONE $?" >> $O/tests.out
