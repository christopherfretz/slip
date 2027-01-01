#!/usr/bin/env python3
"""write-image.py OUT ROOT SLIP TO: writes the run's first image over TO, a copy of ROOT, and TO's own database.

For a run that was stopped: the image is what was judged, not a patch that the tool gave out.
"""
import io
import json
import os
import sys

argv, keep = list(sys.argv), sys.stdout
sys.argv, sys.stdout = argv[:4], io.StringIO()
p4 = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../fourth/fourth.py')
text_ = open(p4).read()
exec(compile(text_[:text_.index('post = {}')], p4, 'exec'))
sys.argv, sys.stdout = argv, keep
to, n = os.path.realpath(argv[4]), 0
assert to != root
for p, (blob, _) in image.items():
    if p.startswith(root + '/'):
        q = to + p[len(root):]
        b = open('%s/store/blobs/%s' % (out, blob), 'rb').read()
        os.remove(q) if os.path.lexists(q) else None
        open(q, 'wb').write(b)
        n += 1
    else:
        print('not in the tree: %s' % p)
db = json.loads(open(out + '/section.json').read().replace(root + '/', to + '/'))
json.dump(db, open(to + '/section.json', 'w'), indent=0)
print('files of the image written: %d of %d; units %d' % (n, len(image), len(db)))
