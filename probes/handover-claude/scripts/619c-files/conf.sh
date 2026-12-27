. $BUILD/619c/env.sh $1
date +%T; /usr/bin/time -v $XT corpus configure llvm; echo "exit $?"; date +%T; $XT corpus status llvm; du -sh $R/corpus/llvm$BUILD
