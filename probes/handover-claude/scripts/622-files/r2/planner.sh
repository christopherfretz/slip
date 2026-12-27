L=$BUILD/622-scratch; rm -f $L/planner.out
bash $L/runt.sh $L/mut2t-base.log test --no-fail-fast -p slip_cli --test relocate_render_verify --test migrate_run -- wp622 rq_ c_linkage
echo "base $(grep '^END\|^test .*FAILED$\|^test result' $L/mut2t-base.log | tr '\n' ' ')" > $L/planner.out
python3 $L/mut2t.py planner-c-linkage >> $L/planner.out 2>&1
