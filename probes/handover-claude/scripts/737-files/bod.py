# bod.py <log>: macro-body sites that readers (or expansions) read as different entities
import sys,collections
E=collections.defaultdict(lambda: collections.defaultdict(set)); own={}
for l in open(sys.argv[1]):
  if not l.startswith('bodyrow\t'): continue
  _,at,cl,ent,rc,prop,main=l.rstrip('\n').split('\t'); E[at][ent].add(main); own[at]=cl
d={a:e for a,e in E.items() if len(e)>1}
two=lambda e: any(x!=y for x in e.values() for y in e.values()) # different sets of units
print('body sites',len(E),collections.Counter(own.values()),'| more than one entity',len(d),collections.Counter(own[a] for a in d),'| of these with a reader that does not have all',sum(two(e) for e in d.values()))
for a,e in sorted(d.items())[:int(sys.argv[2]) if len(sys.argv)>2 else 40]: print(own[a],a.replace('$BUILD/corpus/llvm/',''),{k:len(v) for k,v in e.items()},'TWO' if two(e) else 'same units')
