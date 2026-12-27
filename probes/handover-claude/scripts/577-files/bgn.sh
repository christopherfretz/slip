. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/577 PYTHONDONTWRITEBYTECODE=1; cd $BUILD/wt/577
python3 $BUILD/577-scratch/mut.py M1_movers_pi
bash $BUILD/heavy.sh cargo build -p slip_cli --bin slip && cp $BUILD/target/577/debug/slip $BUILD/577-scratch/slip-n1 && echo built
git checkout -q -- crates
nice -n 10 python3 $NOTES/577-files/go.py $BUILD/577-scratch/slip-n1 all ord,lad 20 > $BUILD/577-scratch/n1-20.log 2>&1
echo matrix done
