import json, subprocess, sys, re, collections, shlex, os
K='/build/slip-helper/target-design-227r-kiln/debug/kiln'
d=json.load(open('/build/slip-helper/corpus/llvm/build/compile_commands.json'))
want=sys.argv[1:]
tot=collections.Counter(); inc=collections.Counter(); ex={}
for e in d:
    if not any(e['file'].endswith(w) for w in want): continue
    a=shlex.split(e['command'])[1:]
    # drop -o X and -c
    out=[]; i=0
    while i<len(a):
        if a[i]=='-o': i+=2; continue
        if a[i]=='-c': i+=1; continue
        out.append(a[i]); i+=1
    r=subprocess.run([K,'-fsyntax-only','-fkiln-dump-written-refs']+out,cwd=e['directory'],capture_output=True,text=True)
    n=0
    for l in r.stdout.splitlines():
        m=re.search(r'routes=(\S+)',l)
        if not m: continue
        n+=1
        tl=l.startswith('token-less')
        role=(l.split()[2] if tl else l.split()[1]); role=re.sub(r'\[\d+\]','',role)
        kind='tl:'+role if tl else role
        spec=' spec=' in l
        v=m.group(1)
        cls='none' if v=='none' else 'incomplete' if v=='incomplete' else 'routes'
        root=('llvm' in v) if cls=='routes' else None
        tot[(kind,spec,cls,root)]+=1
        if cls=='incomplete':
            how=re.search(r'how=(\S+)',l); ud='udir' if ' udir=' in l else 'noudir'
            ent=re.search(r'-> (\S+?)@',l); ne=ent.group(1) if ent else '?'
            k=(kind,spec,how.group(1) if how else 'dflt',ud, 'llvm' if ne.startswith('llvm::') else 'std' if ne.startswith('std::') else 'other')
            inc[k]+=1; ex.setdefault(k,l[:300])
    print(e['file'].split('/')[-1], 'rc',r.returncode,'rows',n, file=sys.stderr)
for k,v in sorted(tot.items(),key=lambda x:-x[1]): print(v,k)
print('--- incomplete')
for k,v in sorted(inc.items(),key=lambda x:-x[1]): print(v,k); print('    ',ex[k])
