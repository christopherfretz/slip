import subprocess as sp,re,sys
from collections import Counter
R='$BUILD/wt/545'
def names(rev):
    cmd=['git','grep','-h','-A7','-E',r'^\s*#\[test\]']+([rev] if rev else ['--cached'])+['--','crates/*.rs','xtask/*.rs']
    if not rev: cmd=['git','grep','--cached','-h','-A7','-E',r'^\s*#\[test\]','--','crates/*.rs','xtask/*.rs']
    c=Counter()
    for block in re.split(r'#\[test\]',sp.run(cmd,cwd=R,capture_output=True,text=True).stdout)[1:]:
        m=re.search(r'\bfn (\w+)',block); c[m[1] if m else '?']+=1
    return c
a,b,m=names('HEAD'),names(sys.argv[1]),names(None); base=names(sp.run(['git','merge-base','HEAD',sys.argv[1]],cwd=R,capture_output=True,text=True).stdout.strip())
print('ours',sum(a.values()),'main',sum(b.values()),'base',sum(base.values()),'merged',sum(m.values()))
print('lost from ours',dict(a-m)); print('lost from main',dict(b-m)); print('removed by main itself',dict(base-b))
