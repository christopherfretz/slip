# full.sh <20|23>: the closure's own build (as the judge and the baseline configure it), in R/full
. $BUILD/619c/env.sh $1
SRC=$R/corpus/llvm/src; B=$R/full
until [ -d $SRC ]; do sleep 3; done
mkdir -p $B/.cmake/api/v1/query $R/tmp; touch $B/.cmake/api/v1/query/codemodel-v2; export TMPDIR=$R/tmp
mapfile -t A < <(sed -n 's/^arg //p' $BUILD/corpus/llvm/configure.stamp | sed "s|^-DCMAKE_CXX_STANDARD=17|-DCMAKE_CXX_STANDARD=$S|; s|^$BUILD/corpus/llvm/src|$SRC|; s|^$BUILD/corpus/llvm$BUILD|$B|")
date +%T; cd $B && cmake "${A[@]}" > cmake.log 2>&1; echo "cmake $?"
python3 -I $BUILD/619c/closure.py $B $SRC > $R/closure.txt; wc -l $R/closure.txt
date +%T
/usr/bin/time -v make -k --output-sync=target SupportTests > support.log 2> support.time; echo "SupportTests make $?"; date +%T
/usr/bin/time -v make -k --output-sync=target LLVMCore > core.log 2> core.time; echo "LLVMCore make $?"; date +%T
[ -x unittests/Support/SupportTests ] && { cd unittests/Support; ./SupportTests > $B/tests.log 2>&1; echo "tests $?"; tail -5 $B/tests.log; }
grep -hE "error:|\*\*\*" $B/support.log $B/core.log | sort | uniq -c | sort -rn | head -40; du -sh $B; date +%T; echo DONE
