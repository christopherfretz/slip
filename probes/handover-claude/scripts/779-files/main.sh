. $ENV_FILE; cd $BUILD/wt/tokdefm; export CARGO_TARGET_DIR=$BUILD/target/tokdefm; mkdir -p $BUILD/tokdef/bin-main
bash $BUILD/heavy.sh cargo build --locked -p slip_cli --bin slip > $BUILD/tokdef/bin-main/out 2>&1; echo "BUILD DONE $?" >> $BUILD/tokdef/bin-main/out
cp $CARGO_TARGET_DIR/debug/slip $BUILD/tokdef/bin-main/slip; cd $BUILD/tokdef
A="v1 v2 v4 v6 v1-beside v2-beside v4-beside v6-beside hdr1 hdr2 hdr4 hdr6 hdr1-beside hdr2-beside hdr4-beside hdr6-beside w1-beside w2-beside w4-beside w6-beside s1 s2 s3 s4 d1 d2 d3 d4"
for b in main m1; do python3 chain.py bin-$b/slip f-$b $A > chain/f-$b.out; LIMS=2,3,4,5,6,7,8,9,10,11,12 python3 chain.py bin-$b/slip g-$b s4 d4 > chain/g-$b.out; done
python3 p-eng.py bin-main/slip main > p-main.out 2>&1; echo ALLDONE >> p-main.out
