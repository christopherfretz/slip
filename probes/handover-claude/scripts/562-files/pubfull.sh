#!/bin/bash
# the same order as the harness, whole selection, with the old publishing build
S=$BUILD/tmp/562-blake; cd $S; M=$BUILD/job76/real/w-Bpub; P=bf3ff5905666a49bb139aa025566e7aad4701432d6d357006e202049de326a2d; OV=c7e70b2d8e9e022dc8b840bdd00974eab742d18759b50526e4eaf1539b68f857
export SLIP_HARNESS=1; B=$BUILD/bin76/slip-pub-rel; mkdir -p pubf
$B parse --store $S/pubf/vs --plan $S/pub/$P.plan $(cat $M/owned) -j 8 > pubf/parse.out 2> pubf/parse.err; echo "parse $?"
mkdir -p pubf/vs/overlays; cp $M/store/overlays/$OV.ovly pubf/vs/overlays/; cp -n $M/store/blobs/* pubf/vs/blobs/
python3 -I -c "
import json
s=json.load(open('$M/s.json')); open('$S/pubf/sel','w').write(''.join(u['observer']+'\n' for u in s['units']))"
$B verify --plan $P --store pubf/vs --declared $M/store/declared/97ee24d9767bb7c41f652cb933ec7f691e5a51dc19bf7a38a1122564e2b4216d.decl --overlay $OV --findings 100000 --locate 16 --report $S/pubf/rep.json --harness-selection pubf/sel --round 1 -j 8 > pubf/v.out 2> pubf/v.err; echo "verify $?"
