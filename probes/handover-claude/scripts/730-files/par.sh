# par.sh <slip> <stds> <workdir> <out> : all programs of $PROGS in 6 streams
S=$1; T=$2; W=$3; O=$4; N=$(python3 -c "
import runpy,os; print(*runpy.run_path(os.environ['PROGS'])['P'])")
rm -f $O.1 $O.2 $O.3 $O.4 $O.5 $O.6
i=0; for n in $N; do i=$((i%6+1)); L[$i]="${L[$i]} $n"; done
for i in 1 2 3 4 5 6; do python3 run.py $S $T $W ${L[$i]} > $O.$i 2>&1 & done; wait; cat $O.1 $O.2 $O.3 $O.4 $O.5 $O.6 > $O
