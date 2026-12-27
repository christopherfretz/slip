# units of the alias key at levels 19/22 for k1,k2: <slip>
B=$1; for f in k1 k2; do for l in 19 22; do d=$PWD/u-$f-$l; mkdir -p $d; cp $f.cpp $d/m.cpp; cd $d; echo '[{"directory":"'$d'","file":"m.cpp","arguments":["clang++","-std=c++20","-fclang-compat='$l'","-c","m.cpp"]}]' > cdb.json
P=$($B plan -j 1 --db cdb.json --store st 2>/dev/null | awk '/^plan /{print $2}'); $B parse -j 1 --plan $P --store st >/dev/null 2>&1; $B units --plan $P --store st --fields > f.txt 2>&1; cd - >/dev/null; done; done
