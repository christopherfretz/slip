# hdrs.sh <tag of a/slip-TAG>... : self-verify tables, lib13 C++23 level 22 and 19, lib16 C++23 level 19
. $ENV_FILE; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO SLIP_JOBSERVER_FIFO; export SLIP_HARNESS=1; cd $BUILD/619-scratch/hdr; mkdir -p tab
G13="--gxx g++-13 --gcc-install-dir /usr/lib/gcc/x86_64-linux-gnu/13"
for T in ${TABS:-13-22 13-19 16-19}; do for t in "$@"; do case $T in
 13-22) o="$G13 --cc g++-13";; 13-19) o="$G13";; 16-19) o="--gxx $BUILD/gcc16/g++-16 --gcc-prefix $BUILD/gcc16/usr/local";; esac
echo "== $T $t"; nice -n 10 python3 run.py --slip ../a/slip-$t --work w/run-$t-$T -j ${J:-6} --flags=-std=c++23 $o ${H:-} 2>tab/$T-$t.err > tab/$T-$t.tsv; tail -1 tab/$T-$t.err; done; done
