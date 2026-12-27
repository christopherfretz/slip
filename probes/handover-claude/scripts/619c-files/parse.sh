# parse.sh <20|23> <a|b>: slip parse over closure + slice. a = the standard's own corpus, b = the C++17 database rewritten
. $ENV_FILE; S=$1; O=$BUILD/619c/parse$S$2; mkdir -p $O; cd $O
if [ $2 = b ]; then DB=$BUILD/619c/syn$S/db.json; SRC=$BUILD/corpus/llvm/src; else DB=$BUILD/619c/cxx$S/corpus/llvm$BUILD/compile_commands.json; SRC=$BUILD/619c/cxx$S/corpus/llvm/src; fi
python3 -I - $DB $SRC $BUILD/619c/cxx20/closure.txt $O/db.json <<'P'
import json,sys,os
db,src,u,o=sys.argv[1:]; w=set(open(u).read().split())
json.dump([e for e in json.load(open(db)) if os.path.relpath(e['file'],src) in w],open(o,'w'))
P
date +%T; /usr/bin/time -v $BUILD/target/main/release/slip parse --db $O/db.json --store $O/store > $O/out.txt 2> $O/err.txt; echo "exit $?"; date +%T; tail -5 $O/out.txt
