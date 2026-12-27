cd $BUILD/755-scratch; . $ENV_FILE; export N=2 VAL=-DINST
B=main=$PWD/slip-rel-main,s3e=$PWD/slip-s3e
r() { nice -n 19 python3 h1.py "$@" > $1.txt 2>&1; echo "$1 done $(date +%T)" >> t.done; }
r d5 $B ord,lad,eng c++17 '^dt-(cref|cvoid)-'
r d6 $B ord,lad c++17 '^dt-(win|one|ptr|cptr|spec|udir|udirD|none)-.*-inst/'
r k6 $B ord,lad c++17 '^(tw-|t2-|t3-)'
r d3 s3e=$PWD/slip-s3e eng c++20,c++23 '^dt-.*-inst/'
