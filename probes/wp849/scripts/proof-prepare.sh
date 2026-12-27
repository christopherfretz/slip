#!/usr/bin/env bash
# copy ROOT to PROOF and name PROOF in every text file of the build folder; times stay, so make rebuilds only what the patch changes
set -euo pipefail
S=$RECIPE_WORK/standin; TREE=root; R=$S/$TREE; P=$S/proof
[ ! -e "$P" ] || { echo "exists: $P"; exit 2; }
mkdir "$P"; cp -a "$R/src" "$P/src"; cp -a "$R/build" "$P/build"
python3 -I - "$R" "$P" <<'P'
import os, sys
r, p = (x.encode() for x in sys.argv[1:]); n = 0; left = []
for d, _, fs in os.walk(os.path.join(p, b'build')):
    for f in fs:
        q = os.path.join(d, f)
        if os.path.islink(q):
            t = os.readlink(q)
            if r in t: left.append(q)
            continue
        b = open(q, 'rb').read()
        if r not in b: continue
        if b'\0' in b[:8192] or f.endswith((b'.o', b'.a')): continue
        s = os.stat(q); open(q, 'wb').write(b.replace(r, p)); os.utime(q, ns=(s.st_atime_ns, s.st_mtime_ns)); n += 1
print('text files with the path changed', n, 'links left', left[:3])
P
