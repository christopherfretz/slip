#!/bin/bash
d=$(mktemp -d $BUILD/616-scratch/ex/kXXXXXX); cat > $d/a.cpp; echo "[{\"directory\":\"$d\",\"file\":\"a.cpp\",\"arguments\":[\"clang++-19\",\"-std=${STDK:-c++20}\",\"-c\",\"a.cpp\"]}]" > $d/c.json
$BUILD/616-scratch/slip-main parse --db $d/c.json --store $d/s -j1 > $d/o 2>&1
$BUILD/616-scratch/slip-main dump $(find $d/s -name '*.shard') | python3 -c "
import json,sys; s=json.load(sys.stdin)['sections']; o=s['outcome']; print('needed nothing' if o['errors'] else ' ok', o['message'][:200], [c['name'][14:] for c in s['counters'] if c['name'].startswith('digest.causes')])"
[ -n "$K" ] && $BUILD/616-scratch/slip-main dump $(find $d/s -name '*.shard') | grep -A12 diag | head -30
find $d -mindepth 1 -delete; rmdir $d
