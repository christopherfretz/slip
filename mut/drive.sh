#!/bin/bash
cd /Volumes/AgentWork/slip-helper/.build/review-185/c/mut || exit 1
: > results.txt
python3 mutants_c.py C1 C2 C3 C4 C5 C6 C7 C8
ZZ_ORDER=lib,tree_spine,corpus python3 mutants_c.py I:R2 I:R8 I:M-WA1 I:O1 I:O2 I:O6 I:MF2b I:MF2c I:SF-A2 I:SF-B1 I:LR1 I:LR2
python3 mutants_c.py I:N7 I:N8 I:N10 I:R7 I:R10 I:M-WA6 I:O7 I:SF-B2 I:SF-D
echo ALLDONE >> results.txt
