. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/589
cd $BUILD/wt/589 && bash $BUILD/heavy.sh cargo build -p slip_cli 2>&1 | grep -E "^error|^warning|Finished|^  *-->"
cp $BUILD/target/589/debug/slip $BUILD/589-probe/slip-fix
cd $BUILD/wt/589s && git submodule update --init kiln 2>&1 | tail -1; git -C kiln rev-parse HEAD
git apply $BUILD/589-probe/fix.patch && git diff --stat
export CARGO_TARGET_DIR=$BUILD/target/589s
bash $BUILD/heavy.sh cargo build -p slip_cli 2>&1 | grep -E "^error|^warning|Finished|^  *-->"
cp $BUILD/target/589s/debug/slip $BUILD/589-probe/slip-355fix
echo built
