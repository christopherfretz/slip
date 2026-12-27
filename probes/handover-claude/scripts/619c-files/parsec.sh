# parsec.sh: C++23, patched source, generated headers of the C++17 build
. $ENV_FILE; O=$BUILD/619c/parse23c; mkdir -p $O; cd $O
sed 's#$BUILD/corpus/llvm/src#$BUILD/619c/cxx23/corpus/llvm/src#g' ../parse23b/db.json > db.json
date +%T; /usr/bin/time -v $BUILD/target/main/release/slip parse --db db.json --store store > out.txt 2> err.txt; echo "exit $?"; date +%T; grep shard out.txt
