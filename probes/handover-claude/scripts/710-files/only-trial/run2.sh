cd $BUILD/lead710; export SLIP_HARNESS=1; unset MAKEFLAGS JOBSERVER_FIFO
python3 -c "
import json;d=json.load(open('cdb.json'));json.dump([e for e in d if e['file'].startswith('a/')],open('cdb-a.json','w'))"
t(){ n=$1; shift; echo "== $n"; $BUILD/target/710/release/slip migrate run --from legacy --to acme "$@" --store s$n -j 2 --patch P$n --summary Q$n --relative-to $BUILD/lead710/src --judged-control --judge-rounds 40 2>&1 | grep -E '^(world|judged|no image|stays|moved)'; rm -rf img$n; cp -r src img$n; [ -s P$n ] && patch -s -p0 -d img$n < P$n; wc -c < P$n; for f in a/a.cpp a/a2.cpp b/b.cpp b/c.cpp; do (cd img$n; clang++-19 -std=c++23 -fsyntax-only $f 2>&1 | grep error: | head -1; ); done; }
t filtered --db cdb-a.json --owned src/a
t whole-owned-a --db cdb.json --owned src/a
t whole-owned-all --db cdb.json --owned src
t only-owned-all --db cdb.json --owned src --only a/
