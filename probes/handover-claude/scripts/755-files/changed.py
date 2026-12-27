import filecmp,os,collections
A='$BUILD/755-accept/'; S='$BUILD/corpus755/llvm/src/'
own=set(open(A+'control.lst').read().split())
L=[l for l in open(A+'harness.lst').read().split()+open(A+'unread.lst').read().split() if not filecmp.cmp(S+l,A+'after/'+l,shallow=False)]
open(A+'renamed.lst','w').write('\n'.join(L)+'\n'); u=set(open(A+'unread.lst').read().split())
print(len(L),collections.Counter('unread owned headers' if p in u else '/'.join(p.split('/')[:4 if 'include' in p else 3]) for p in L))
C=[l for l in sorted(own) if os.path.exists(S+l) and not filecmp.cmp(S+l,A+'control/'+l,shallow=False)]; print('control, owned files changed',len(C))
