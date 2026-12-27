. $ENV_FILE; cd $BUILD/755-scratch; s=$SECONDS; date +%T > parse-clos.log; R=$BUILD/corpus13g/llvm
nice -n 5 ./slip-c-a893a508f4 parse --db db13g-closure-all.json --owned $R/src/llvm --owned $R/src/third-party --rebuilt $R$BUILD --store $BUILD/755-scratch/parse-store >> parse-clos.log 2>&1; echo "parse closure rc $? $((SECONDS-s))s $(date +%T)" >> t.done
