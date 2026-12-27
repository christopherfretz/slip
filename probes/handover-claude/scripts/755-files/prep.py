# prep.py: from the g++ build of the unchanged tree, the files SupportTests reads or compiles that the patch does not own -> harness.lst (renamed on both after sides).
# control.lst: what the published patch owns, for the control's rename by text.
import glob,os,re,subprocess
A='$BUILD/755-accept'; S='$BUILD/corpus755/llvm/src/'; B=A+'/gcc-before/'
R='$BUILD/corpus755/llvm/migrate/llvm-mason-3328566-1798126315554505574'
patched={l[4:].split('\t')[0].strip() for l in open(R+'/final.patch',errors='replace') if l.startswith('+++ ')}
own=re.compile(r'llvm/(include/llvm/(ADT|Config|Demangle|Support)|lib/(Support|Demangle))/')
read=set()
for d in glob.glob(B+'**/*.o.d',recursive=True):
  if '/utils/' in d or 'TableGen' in d.split('CMakeFiles')[0]: continue
  for w in open(d).read().replace('\\\n',' ').split()[1:]:
    p=os.path.normpath(w if w[0]=='/' else os.path.join(B,w)); read.add(p)
src={p[len(S):] for p in read if p.startswith(S)}; gen={p[len(B):] for p in read if p.startswith(B)}
H=sorted(p for p in src if not own.match(p) and p not in patched and p[-2:]!='.c')
unread=sorted(p for p in src if own.match(p) and p not in patched)
C=sorted(set(patched)|{p for p in src if own.match(p) and p[-2:] not in('.c','.S')}|{'llvm/include/llvm/Config/abi-breaking.h.cmake'})
open(A+'/harness.lst','w').write('\n'.join(H)+'\n'); open(A+'/control.lst','w').write('\n'.join(C)+'\n')
import collections
print('read',len(src),'harness',len(H),collections.Counter('/'.join(p.split('/')[:4]) if 'include' in p else '/'.join(p.split('/')[:3]) for p in H)); print('owned, read, not patched',len(unread),unread[:60]); print('generated',sorted(gen))
print('patched not in read',len([p for p in patched if p not in src]))
import json
q=json.load(open(R+'/summary.json')); u=q['unread_owned_headers']; un={(x if isinstance(x,str) else x.get('path',str(x))) for x in u}; un={x.split('/src/')[-1] for x in un}
ns=[p for p in unread if re.search(r'\bllvm\s*(::|\{)',open(S+p,errors='replace').read())]
print('unpatched and naming llvm::/namespace llvm:',[(p,'unread' if p in un else 'READ BY THE SLICE') for p in ns])
U=[p for p in ns if p in un]; open(A+'/unread.lst','w').write('\n'.join(U)+'\n'); print(len(U),'unread owned headers go with the harness')
