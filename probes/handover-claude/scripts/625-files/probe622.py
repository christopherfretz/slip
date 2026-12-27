#!/usr/bin/env python3
# builds the local branch probes/c-linkage-split-2 (no worktree) from the saved programs and the runs of main
import os,subprocess,sys
sys.dont_write_bytecode=True; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from cases import CASES
W='$BUILD/wt/625'; O='$BUILD/625-scratch'; D='c-linkage-split-2'; BASE=sys.argv[1]
P=[('ordinary-mode-41-42','ch-constexpr-pick','p622-main3-20','ordinary'),('ordinary-mode-control','ch-plain','p622-main3-20','ordinary'),
   ('ladders-using-71-72','cu-c-target-legacy','p622-main3-20','ladders'),('ladders-using-control','cs-m-plain','p622-main3-20','ladders')]
env=dict(os.environ,GIT_INDEX_FILE=O+'/probe.index')
def g(*a,inp=None): 
    r=subprocess.run(['git','-C',W,*a],env=env,input=inp,capture_output=True,text=True)
    if r.returncode: sys.exit(' '.join(a)+': '+r.stderr)
    return r.stdout.strip()
g('read-tree',BASE)
def add(path,text): g('update-index','--add','--cacheinfo','100644,'+g('hash-object','-w','--stdin',inp=text)+','+D+'/'+path)
for d,c,run,mode in P:
    for f,t in CASES[c]['files'].items(): add(f'{d}/before/{f}',t)
    p=open(f'{O}/{run}/{c}-20-{mode}/p.patch').read()
    assert '$BUILD' not in p,p
    add(f'{d}/published.patch',p)
add('run.sh','''#!/bin/sh
# Each program before and after its published patch, with both compilers.
here=$(cd "$(dirname "$0")" && pwd); w=$(mktemp -d)
for p in ordinary-mode-41-42 ordinary-mode-control ladders-using-71-72 ladders-using-control; do
  cp -r "$here/$p/before" "$w/$p-before"; cp -r "$here/$p/before" "$w/$p-after"
  patch -s -p0 -d "$w/$p-after" -i "$here/$p/published.patch"
  for s in 20 23; do for i in before after; do for cc in clang++-19 g++-14; do
    "$cc" -std=c++$s -w -I"$w/$p-$i" "$w/$p-$i/m.cpp" "$w/$p-$i/b.cpp" -o "$w/prog" 2>/dev/null && { "$w/prog"; v=$?; } || v="does not link"
    echo "$p c++$s $i $cc $v"
  done; done; done
done
''')
add('README.md',open(os.path.dirname(os.path.abspath(__file__))+'/probe622-readme.md').read())
t=g('write-tree'); c=g('commit-tree',t,'-p',BASE,inp='Probe: C-linkage definitions split by a move, two more ways\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n')
g('branch','-f','probes/c-linkage-split-2',c); print(c)
