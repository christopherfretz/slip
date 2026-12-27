export SLIP=$BUILD/target/636/release/slip:$BUILD/target/main-01ba21a98e/release/slip
O=$BUILD/590-scratch/count/all2; mkdir $O || exit 1
for s in $(ls -d $BUILD/corpus*/llvm/migrate/*/migrate-store); do
  [ -d $s/shards ] || { echo "$s" >> $O/noshards; continue; }
  python3 shared_directives.py -v $s >> $O/txt 2>> $O/err || echo "$s" >> $O/failed
done
echo "stores counted $(grep -c '^/' $O/txt), failed $(cat $O/failed 2>/dev/null | wc -l), without shards $(cat $O/noshards 2>/dev/null | wc -l)"
grep "^/" $O/txt | sed 's/^[^ ]* //' | sort | uniq -c | sort -rn
grep "^   " $O/txt | sed 's#$BUILD/corpus[0-9]*/llvm/##' | sort | uniq -c | sort -rn | cut -c1-260 | head -40
sort $O/err 2>/dev/null | uniq -c | sort -rn | cut -c1-250 | head -5
