# all.sh <label> <binary>: every program in both modes
. $ENV_FILE; cd $BUILD/target/579/p579/run
for p in ../programs/* ../programs-with-mover/* ../programs-extra/* ../programs-stringized/*; do for m in ord lad; do echo "$m $p"; done; done \
 | xargs -P 6 -L 1 sh -c 'timeout 600 python3 tri.py '$2' '$1' $0 $1 || echo "{\"prog\":\"$(basename $1)\",\"bin\":\"'$1'\",\"mode\":\"$0\",\"err\":\"runner $?\"}"' > $1.jsonl 2>$1.err
wc -l $1.jsonl $1.err
