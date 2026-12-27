L=$BUILD/622-scratch; R=$L/run.sh; rm -f $L/last.out $L/own3.out
t(){ n=$1; shift; bash $R $L/F-$n.log test --no-fail-fast "$@"; echo "$n $(grep -h '^END\|^test .*FAILED$\|^error\[\|^test result' $L/F-$n.log | tr '\n' ' ')" >> $L/last.out; }
bash $L/own3.sh
echo "checks $(grep -a '^head\|^checks rc\|dirty' $L/checks3.log | cut -c1-80| tr '\n' ' ')" >> $L/last.out
t wiall -p slip_cli --test verify_wrong_images &
t digest -p slip_digest --test differ --test equal --test reach --test rules --test rule_use --test tree_spine --test map --test gpat --test indeterminate --lib &
t refactor -p slip_refactor --test relocate_render --test relocate_requalify --test wp254_own_g --test wp406_paired_routes &
t model -p slip_model -p slip_verify --test c_homes --test sections --test formats --test agreement --test compare --test groups --test run &
t older -p slip_cli --test migrate_run -- wp329 wp567 wp569 wp571
wait; echo DONE >> $L/last.out
