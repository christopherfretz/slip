cd $BUILD/briefs/574-probes
until grep -q ^exit mbuild2.log; do sleep 5; done; sleep 3
rm -f vb.done
SLIP_MUT=COLTIE,W bash all.sh $PWD/tmp/slip-mut2 $PWD/w $PWD/w.log p71-tie-between-movers p70-tie-inside-a-macro-with-a-mover
SLIP_MUT=SKIP,VBOTH bash all.sh $PWD/tmp/slip-mut2 $PWD/vb $PWD/vb.log p71-tie-between-movers u01-assert-two-files u02-assert-one-file u05c-same-assert-types-of-two-sizes u11-asm-two-files u16-assert-names-a-mover p30-included-assert-two-openings u03-assert-in-unnamed-ns-two-files n10-static-function
SLIP_MUT=VBOTH python3 hand.py $PWD/tmp/slip-mut2 $PWD/hand-vb > hand-vb.log 2>&1
echo ok > vb.done
