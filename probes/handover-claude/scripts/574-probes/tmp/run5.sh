. $ENV_FILE; cd $BUILD/briefs/574-probes; B=$PWD/tmp/slip-new5; C="$(cd cases; ls | grep -v '^z')"
bash all.sh $B $PWD/P-ord $PWD/P-ord.log $C
MIGRATE_OPTS="--site-ladders --judge-rounds 10" bash all.sh $B $PWD/P-lad $PWD/P-lad.log $C
echo done > /tmp/run5.done
