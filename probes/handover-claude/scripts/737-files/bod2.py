# bodies whose expansions differ in the ENTITY'S NAMESPACE (template arguments and last name cut), at least one in the moving root
import sys,collections,re
E=collections.defaultdict(lambda: collections.defaultdict(set)); 
def ns(e):
  while re.search(r'<[^<>]*>',e): e=re.sub(r'<[^<>]*>','',e)
  e=re.sub(r'\(.*','',e); return e.rsplit('::',1)[0] if '::' in e else ''
tot=set()
for l in open(sys.argv[1]):
  if l.startswith('bodyrow\t'):
    _,at,cl,ent,rc,prop,main=l.rstrip('\n').split('\t'); tot.add(at); E[at][ns(ent)].add(main)
d={a:e for a,e in E.items() if len(e)>1 and any(k.split('::')[0]=='llvm' for k in e)}
print('sites',len(tot),'differ in namespace, one under llvm:',len(d))
for a,e in sorted(d.items()): print('  ',a.split('/llvm/')[-1],{k:len(v) for k,v in e.items()})
