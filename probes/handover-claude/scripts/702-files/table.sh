. $ENV_FILE; cd $BUILD/702-scratch; export SLIP=$PWD/slip-b4
for c in tcase/*; do for s in c++17 c++20 c++23; do for w in before now; do echo "$PWD/$c $s $w open"; echo "$PWD/$c $s $w"; done; done; done | xargs -P 10 -L 1 python3 case.py > table.out 2>table.err
sort -o table.out table.out; wc -l table.out table.err; grep -c PUB table.out; grep -E "DIFFERENT|NO SUMMARY|ERR" table.out
