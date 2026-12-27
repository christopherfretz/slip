#!/bin/bash
# parse into a clean verify store, copy the published overlay and blobs, verify: the harness's own order
S=$BUILD/tmp/562-blake; P=9b0cbec32698a28258ec5ecbecf4a0103bd3a63ac22cd15ad253a36b4b128589; OV=db2428ee992098c162daac9100d483de236519f3c72c55224434f8450cfe3938
B=$BUILD/bin76/slip-c4b; export SLIP_HARNESS=1; cd $S; M=$BUILD/job76/real/w-C4
$B parse --store $S/vs --plan $S/store/plans/$P.plan $(cat $M/owned) -j 8 > parse.out 2> parse.err; echo "parse rc $?"
cp -n $S/store/blobs/* $S/vs/blobs/ 2>/dev/null; mkdir -p $S/vs/overlays; cp -a $S/store/overlays/$OV.ovly $S/vs/overlays/
$B verify --plan $P --store $S/vs --declared $S/store/declared/fd42294e6c256c6a7552a4a461aef8e767c6625a770b2b8bca00987039ab208e.decl --overlay $OV --findings 100000 --locate 16 --report $S/repall.json --harness-selection $S/selall --round 1 -j 8 > vall.out 2> vall.err; echo "verify rc $?"
