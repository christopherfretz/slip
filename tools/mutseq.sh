#!/bin/bash
# runs the probe-mutant checks one after another
T=/Volumes/AgentWork/slip-helper/.build/review-106/d/tools
ALL=$(cat $T/allp.txt)
bash $T/probes.sh headall $ALL
for M in R-MF2-ext X13 X13+SW-M3+SW-M4 X03 D2 D5 D6 D8 X09 X02\' R-MF2-gate; do
  L=mut_$(echo "$M" | tr "+'" "_p")
  bash $T/mutp.sh $L "$M" $ALL
done
echo SEQDONE
