# syn.sh <20|23>: way (b), the C++17 database with -std rewritten, syntax only, closure + slice units
. $ENV_FILE; S=$1; O=$BUILD/619c/syn$S; mkdir -p $O
sed "s/-std=c++17/-std=c++$S/g" $BUILD/corpus/llvm$BUILD/compile_commands.json > $O/db.json
python3 -I $BUILD/619c/syntax.py $O/db.json $BUILD/corpus/llvm/src $BUILD/619c/cxx20/closure.txt $O
date +%T; make -k --output-sync=target -C $O > $O/make.log 2>&1; date +%T; ls $O | grep -c 'ok$'; grep '^FAIL' $O/make.log | sort; echo DONE
