cd $BUILD/briefs/574-probes
./all.sh tmp/slip-new2 $PWD/N-ord N-ord.log $(ls cases | grep -v p8[01])
MIGRATE_OPTS="--site-ladders --judge-rounds 10" ./all.sh tmp/slip-new2 $PWD/N-lad N-lad.log $(ls cases | grep -v p8[01])
CXXSTD=c++26 ./all.sh tmp/slip-new2 $PWD/N-ord26 N-ord26.log $(ls cases | grep p8[01])
CXXSTD=c++26 MIGRATE_OPTS="--site-ladders --judge-rounds 10" ./all.sh tmp/slip-new2 $PWD/N-lad26 N-lad26.log $(ls cases | grep p8[01])
echo done > tmp/runnew.done
