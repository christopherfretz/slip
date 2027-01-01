#!/usr/bin/env python3
"""places.py OUT ROOT SLIP FILE:PATTERN...: what each image of a run has at the places of the source where PATTERN matches.

The images are in the order of the judgments. A line that no edit touched is shown as `as it was`. FILE is the end of a path.
"""
import difflib
import glob
import json
import os
import re
import subprocess
import sys

out, root, slip, asked = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2]), sys.argv[3], sys.argv[4:]
images = []
for p in sorted(glob.glob(out + '/store/overlays/*.ovly'), key=os.path.getmtime):
    d = subprocess.run([slip, 'dump', p], stdout=subprocess.PIPE, env=dict(os.environ, SLIP_HARNESS='1')).stdout
    k = d.index(b'[', d.index(b'"files"'))
    files = json.JSONDecoder().raw_decode(d[k:].decode())[0]
    images.append({f['path']: f['post']['content'] for f in files if f.get('post')})
print('images:', len(images))
for a in asked:
    end, pattern = a.split(':', 1)
    path = next(p for p in subprocess.run(['git', '-C', root, 'ls-files'], stdout=subprocess.PIPE, text=True).stdout.split('\n') if p.endswith(end))
    src = open(root + '/' + path).read().split('\n')
    texts = [open('%s/store/blobs/%s' % (out, i[root + '/' + path])).read().split('\n') if root + '/' + path in i else src for i in images]
    print('\n' + path)
    for n, line in enumerate(src):
        if not re.search(pattern, line):
            continue
        print('  %d: %s' % (n + 1, line.strip()))
        for j, t in enumerate(texts):
            new = None
            for op, a0, a1, b0, b1 in difflib.SequenceMatcher(None, src, t, autojunk=False).get_opcodes() if t is not src else []:
                if op != 'equal' and a0 <= n < a1:
                    new = ' / '.join(x.strip() for x in (t[b0 + n - a0:b0 + n - a0 + 1] if a1 - a0 == b1 - b0 else t[b0:b1]))
            print('    image %d: %s' % (j + 1, new or 'as it was'))
