. $ENV_FILE; cd $BUILD/briefs/574-probes; B=$PWD/tmp/slip-new4; C="$(cd cases; ls | grep -v '^z')"
bash all.sh $B $PWD/M-ord $PWD/M-ord.log $C
MIGRATE_OPTS="--site-ladders --judge-rounds 10" bash all.sh $B $PWD/M-lad $PWD/M-lad.log $C
echo done > /tmp/run4.done
