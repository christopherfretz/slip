#!/usr/bin/env python3
"""gen.py OUT [NAME...]: writes the programs of names.txt (and with --right their twins that keep the value).
OUT/NAME/{dep/d.h,s/m.cpp,post/m.cpp,rule}: the read-only header, the source, the image after the move, the declared rule."""
import pathlib,sys
here=pathlib.Path(__file__).parent; sys.path.insert(0,str(here)); import inner
a=[x for x in sys.argv[1:] if x!='--right']; out=pathlib.Path(a[0]); names=a[1:] or (here/'names.txt').read_text().split()
if '--right' in sys.argv: names+=[n.replace('-wrong','-right') for n in names]
for n in names:
    dep,pre=inner.P[n]; w=out/n
    for f,t in(('dep/d.h',dep),('s/m.cpp','#include "d.h"\n'+pre),('post/m.cpp','#include "d.h"\n'+pre.replace('legacy','acme')),('rule','relocate legacy => :: acme\n')):
        (w/f).parent.mkdir(parents=True,exist_ok=True); (w/f).write_text(t)
print(len(names),'programs')
