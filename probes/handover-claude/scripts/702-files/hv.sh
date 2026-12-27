S=$BUILD/702-scratch/slip-base; H=$BUILD/702-scratch; export SLIP_HARNESS=1
hv(){ i=$1; shift; for std in 17 20 23; do W=$H/hv/$i-$std; mkdir -p $H/hv; find $W -mindepth 1 -delete 2>/dev/null; mkdir -p $W
cp -r $H/tw/$i/own $W/src; cp -r $H/hand/$i/own $W/post
python3 - $W $std <<'P'
import json,sys
d,std=sys.argv[1:]
json.dump([{"directory":d+"/src","file":"m.cpp","arguments":["clang++-19","-std=c++"+std,"-c","m.cpp"]}],open(d+"/cdb.json","w"))
P
$S parse -j 1 --db $W/cdb.json --owned $W/src --store $W/store > $W/parse 2>&1; plan=$(sed -n 's/^plan //p' $W/parse)
{ echo 'relocate legacy => :: acme'; for k in "$@"; do echo "kept $k"; done; echo enumerate; } > $W/rule
$S declare --plan $plan --from $W/rule --out $W/decl --owned $W/src --root $W/src --post $W/post --store $W/store --existing-list $W/existing > $W/declare 2>&1
$S verify -j 1 --plan $plan --declared $W/decl --root $W/src --post $W/post --findings 20 --locate 20 --report $W/report.json --store $W/store > $W/out 2>&1
echo "$i c++$std: exit $?, $(grep '^verdict' $W/out)"; grep -h '^finding\|^slip' $W/declare $W/out | cut -c1-260 | sort -u | sed 's/^/    /'; done; }
hv better-stays 'legacy::Arg' 'legacy::take(const legacy::Arg &)'
hv hidden-friend 'legacy::Arg'
hv macro-friend 'legacy::Arg' 'legacy::Own' 'legacy::Base'
hv dest-better 'legacy::Arg' 'legacy::Base'
hv dependent-wrong 'legacy::Arg'
