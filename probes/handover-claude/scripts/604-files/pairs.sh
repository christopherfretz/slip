cd $BUILD/604-scratch; . $ENV_FILE; O="--closed-world --placement-assumptions --judged-control --judge-rounds 1"
bash ./runset.sh $BUILD/bin76/slip-m604h pairBS "$O" /lib/IR/ConvergenceVerifier.cpp /unittests/Support/BinaryStreamTest.cpp > set/pairBS.log 2>&1
M604A=1 bash ./runset.sh $BUILD/604-scratch/slip-e pairBSp1 "$O" /lib/IR/ConvergenceVerifier.cpp /unittests/Support/BinaryStreamTest.cpp > set/pairBSp1.log 2>&1
DBGH=1 M604A=1 bash ./runset.sh $BUILD/604-scratch/slip-e4 oneCV4 "$O" /lib/IR/ConvergenceVerifier.cpp > set/oneCV4.log 2>&1
echo finished > set/pairs.done
