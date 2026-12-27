import json,re,os,collections
A='$BUILD/713c-accept/after/'; B=A+'build-dir/'; W='$BUILD/752-accept23/beforep/'
def rd(p):
    t=open(p,errors='replace').read(); return [set(re.findall(r'^\[ *'+w+r' *\] ([\w/]+\.[\w/]+)',t,re.M)) for w in('RUN','OK','FAILED','SKIPPED')]
a,b=rd(A+'tests.log'),rd(W+'tests.log'); print('after',[len(x) for x in a],'reference',[len(x) for x in b],'names differ',[sorted(x^y) for x,y in zip(a,b)])
d=json.load(open('$BUILD/755-scratch/db13gp-closure-all.json')); C='$BUILD/corpus13gp/llvm/'
fl=lambda c:[w for w in (c['arguments'] if 'arguments' in c else __import__('shlex').split(c['command']))]
cc=json.load(open(B+'compile_commands.json')); mine=collections.defaultdict(list)
for c in cc: mine[c['output'] if 'output' in c else None].append(c)
units=set(); done=set(); miss=[]; diff=collections.Counter(); T=collections.Counter(); TM=collections.Counter()
for x in d:
    f=x['file'].replace(C,''); src=f.endswith(('.cpp','.c','.cc')); o=x['output']; t=re.search(r'([^/]+)\.dir/',o)[1]; T[t]+=1
    if src: units.add(f)
    if os.path.exists(B+o): src and done.add(f)
    else: miss.append(o); TM[t]+=1
    m=mine.get(o)
    if not m: diff['no command '+o]+=1; continue
    n=lambda w:w.replace(A+'image/',C).replace(A+'build-dir',C+'build')
    u=[n(w) for w in fl(m[0])]; v=[w for w in x['arguments']]
    diff[(tuple(w for w in u if w not in v),tuple(w for w in v if w not in u))]+=1
print('commands',len(d),'without object',len(miss),miss[:12]); print('source units',len(units),'compiled',len(done),'not',sorted(units-done)[:20]); print('missing by target',dict(TM))
for k,n in diff.most_common(8): print(n,k)
