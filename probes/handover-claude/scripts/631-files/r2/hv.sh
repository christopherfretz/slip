# hv.sh <name> <std> : hand verify of p/<name>
unset MAKEFLAGS JOBSERVER_FIFO SLIP_JOBSERVER_FIFO; export SLIP_HARNESS=1
S=${SLIP:-$BUILD/target/472f/debug/slip}; D=$BUILD/631r/hv/$1-$2; mkdir -p $D; find $D -mindepth 1 -delete
cp -r $BUILD/631r/p/$1/pre $BUILD/631r/p/$1/post $D/; echo "[{\"directory\":\"$D/pre\",\"file\":\"$D/pre/m.cpp\",\"command\":\"clang++-19 -std=$2 -c m.cpp\"}]" > $D/cdb.json
printf "relocate legacy => :: acme\nenumerate\n" > $D/r.txt
P=$($S parse -j1 --db $D/cdb.json --store $D/st --owned $D/pre | sed -n 's/^plan //p'); echo plan $P
$S declare --plan $P --store $D/st --root $D/pre --post $D/post --from $D/r.txt --out $D/d.decl --owned $D/pre | tail -3
$S verify --plan $P --store $D/st --root $D/pre --post $D/post --declared $D/d.decl -j1 --report $D/rep.json; echo rc $?
