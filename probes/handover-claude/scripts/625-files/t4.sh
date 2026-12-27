rsync -rl --checksum --delete --exclude=/kiln --exclude=/.git --exclude=/target $BUILD/625-scratch/mtree/ $BUILD/625-scratch/c2/
cd $BUILD/625-scratch/c2; find crates xtask -name '*.rs' -exec touch {} +
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/625t
t() { echo "== MUT=$1 $2"; MUT=$1 bash $BUILD/heavy.sh cargo test --no-fail-fast -p slip_cli --test migrate_run -- $2 2>&1 | grep "FAILED$\|FAILED \|panicked\|left:\|right:\|test result\|^error\|^warning\|-->\|image" | cut -c1-260; }
t base "wp625 wp622 wp584 wp378"
t nostay622 "wp625 wp622"
t no622 "wp625 wp622"
for m in noalias nostayedflag ownedignored firstdecl macrobarrier nolocal nosplitmember; do t $m wp625; done
echo END; date
