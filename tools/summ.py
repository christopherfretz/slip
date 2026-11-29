#!/usr/bin/env python3
"""summ.py LOG : per zz probe, the side-B indeterminate units (main ones, then <operands>) and the seen lines."""
import re, sys
t = open(sys.argv[1]).read()
blocks = re.split(r'\n(?=(?:differ|equal|indeterminate)/_/zz_)', t)
seen = set()
for b in blocks:
    m = re.match(r'((?:differ|equal|indeterminate)/_/(zz_\S+?)):', b)
    if not m: continue
    name = m.group(2); seen.add(name)
    lines = b[len(m.group(1))+2:].split('\n')
    ia = [l for l in lines if l.startswith('side A: indeterminate')]
    ib = [l for l in lines if l.startswith('side B: indeterminate') and not re.match(r'side B: indeterminate (U|AW) \(', l)]
    main_b = [re.sub(r'^side B: indeterminate ', '', l) for l in ib if '::<operands>' not in l.split(' (')[0]]
    ops_b = [l for l in ib if '::<operands>' in l.split(' (')[0]]
    seen_l = [l for l in lines if l.startswith('seen but not expected') or l.startswith('expected but not seen') or 'differs' in l or 'only in' in l]
    print(f"{name}: B-indet-main={len(main_b)} B-indet-ops={len(ops_b)} A-indet={len(ia)}")
    for l in main_b: print("    Bi:", l[:200])
    for l in seen_l: print("    ", l[:300])
