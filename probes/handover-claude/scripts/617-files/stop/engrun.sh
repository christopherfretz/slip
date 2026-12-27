cd $BUILD/617-scratch
run() { STDS=$3 env -u MAKEFLAGS -u CARGO_MAKEFLAGS -u JOBSERVER_FIFO -u SLIP_JOBSERVER_FIFO nice -n 10 python3 hard.py $1 $BUILD/617-scratch/$2 5 jud; }
until [ -s slip-engb ]; do sleep 2; done; sleep 5
echo "== b23"; run engb23 slip-engb c++23
until grep -q rc= eng-u.txt; do sleep 3; done; sleep 5
echo "== u23"; run engu23 slip-engu c++23
echo "== b20"; run engb20 slip-engb c++20
echo "== u20"; run engu20 slip-engu c++20
echo ALLDONE
