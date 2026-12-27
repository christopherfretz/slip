#!/bin/bash
# mut2.sh <slip>: the last links: the barrier at a lone unnamed unit (W) and copies of one content key (TIE).
cd "$(dirname "$0")"; P=$PWD
C="k01-static-assert k01-static-assert-two k02-using-directive-two k03-using-enum-two k11-static-assert-in-anonymous-namespace-two k30-static-assert-in-header-two m1-static-assert-beside-mover-two m2-static-assert-between-movers-two m4-static-assert-beside-stayer-and-mover-two m5-two-static-asserts-two m6-static-assert-between-movers-own-lines-two w1-other-opening-without-unit-two x1-same-assert-two-openings x2-same-assert-macro-and-direct x3-same-assert-macro-and-direct-two x4-same-plain-assert-other-tu-two x5-control-function-stayer-same-assert-two x7-plain-assert-beside-refused-two"
for m in M2,W M2,W,TIE; do SLIP_MUT=$m bash all.sh $1 $P/out-mut-$m $P/mut-$m.out $C; done; echo done > mut2.done
