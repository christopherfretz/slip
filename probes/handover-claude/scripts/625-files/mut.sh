# mut.sh <name> <file> <python old> <python new>: build with the mutant in the tree, run wp625 tests, restore
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/625; cd $BUILD/wt/625
cp "$2" $BUILD/625-scratch/mut.bak
python3 - "$2" "$3" "$4" <<'P' || exit 9
import sys
p,a,b=sys.argv[1:]; s=open(p).read(); assert s.count(a)==1,s.count(a); open(p,'w').write(s.replace(a,b))
P
L=$BUILD/625-scratch/mut-$1.log
$BUILD/heavy.sh cargo test -p slip_refactor --test relocate_survey --no-run > $L 2>&1 || { cp $BUILD/625-scratch/mut.bak "$2"; exit 8; }
(cd crates/slip_refactor && $(grep -o '$BUILD/target/625/debug/deps/relocate_survey-[0-9a-f]*' $L | tail -1) --test-threads 3 wp625) >> $L 2>&1
$BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run >> $L 2>&1 && bash $BUILD/625-scratch/t2.sh $L.cli ${MF:-wp625}; echo $1 >> $BUILD/625-scratch/muts.through
cp $BUILD/625-scratch/mut.bak "$2"
