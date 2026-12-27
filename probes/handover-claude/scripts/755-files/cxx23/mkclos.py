# mkclos.py: the `support` closure (SupportTests + LLVMCore, by CMake's codemodel) of the gnu++23 corpus as a database: word g++-13, 13 directory forced, no -fno-lifetime-dse
import json,glob,os,tomllib
B='$BUILD/corpus13g/llvm$BUILD'; S='$BUILD/corpus13g/llvm/src'; W='$BUILD/755-scratch'
R=B+'/.cmake/api/v1/reply/'
idx=json.load(open(sorted(glob.glob(R+'index-*.json'))[-1]))
cm=json.load(open(R+[o for o in idx['objects'] if o['kind']=='codemodel'][0]['jsonFile']))
T={t['id']:json.load(open(R+t['jsonFile'])) for t in cm['configurations'][0]['targets']}
top=cm['paths']['source']; units=set()
for root in('SupportTests','LLVMCore'):
    st=[i for i,t in T.items() if t['name']==root]; seen=set()
    while st:
        i=st.pop()
        if i in seen: continue
        seen.add(i); st+=[d['id'] for d in T[i].get('dependencies',[])]
    for i in seen:
        for s in T[i].get('sources',[]):
            if 'compileGroupIndex' in s: units.add(os.path.normpath(os.path.join(top,s['path'])))
db=json.load(open(B+'/compile_commands.json')); out=[]; have=set()
for e in db:
    f=os.path.normpath(os.path.join(e['directory'],e['file']))
    if f in units: have.add(f); out.append(e)
old={e['file']:e for e in json.load(open(W+'/db13g-less4.json'))}
import shlex
for e in out:
    c=e.get('command') or shlex.join(e['arguments'])
    a=shlex.split(c); pass
    a=[x for x in a if x!='-fno-lifetime-dse']; a.insert(1,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13')
    e.pop('command',None); e['arguments']=a
print('units',len(units),'entries',len(out),'missing',sorted(units-have))
json.dump(out,open(W+'/db13g-closure-all.json','w'),indent=0)
o=[e for e in out if e['file'] in old]; print('shared with the slice',len(o)); x=o[0]; y=old[x['file']]; print(shlex.join(x['arguments'])[:400]); print((y.get('command') or shlex.join(y['arguments']))[:400])
print(sum((old[e['file']].get('command') or shlex.join(old[e['file']]['arguments']))==shlex.join(e['arguments']) or old[e['file']].get('arguments')==e['arguments'] for e in o))
