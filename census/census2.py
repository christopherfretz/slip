import json, subprocess, sys, re, collections, shlex
K='/build/slip-helper/target-design-227r-kiln/debug/kiln'
d=json.load(open('/build/slip-helper/corpus/llvm/build/compile_commands.json'))
want=sys.argv[1:]
C=collections.Counter(); ex={}
def note(k,l):
    C[k]+=1; ex.setdefault(k,l[:340])
for e in d:
    if not any(e['file'].endswith(w) for w in want): continue
    a=shlex.split(e['command'])[1:]; out=[]; i=0
    while i<len(a):
        if a[i]=='-o': i+=2; continue
        if a[i]=='-c': i+=1; continue
        out.append(a[i]); i+=1
    r=subprocess.run([K,'-fsyntax-only','-fkiln-dump-written-refs']+out,cwd=e['directory'],capture_output=True,text=True)
    print(e['file'].split('/')[-1],'rc',r.returncode,file=sys.stderr)
    for l in r.stdout.splitlines():
        tl=l.startswith('token-less')
        f=l.split()
        if len(f)<4: continue
        role=('tl:'+re.sub(r'\[\d+\]','',f[2])) if tl else f[1]
        if not tl and role not in('expr','operator','ud-suffix','type','template','decl','using','member','nns','ctor','dtor'): role='other:'+role
        m=re.search(r' routes=(\S+)',l); how=re.search(r' how=(\S+)',l); how=how.group(1) if how else 'dflt'
        ent=re.search(r' -> (\S+)',l); ent=ent.group(1) if ent else ''
        found=re.search(r' found=(\S+)',l); found=found.group(1) if found else ''
        spec=' spec=' in l
        hin=re.search(r' (?:in|spec)=(\S+)',l); hin=hin.group(1) if hin else ''
        hroot='H:llvm' if hin.startswith('llvm::') else 'H:out'
        if how in('adl','both') and not m: note(('HOLE how=adl/both without routes',role,spec),l)
        if role in('operator','ud-suffix') and ent and not ent.startswith('(') and not m and ' def=' not in l: note(('operator row with entity, no routes= (member/qualified?)',role,how,spec),l)
        if m:
            v=m.group(1)
            if v=='incomplete': note(('INCOMPLETE',role,how,spec),l); continue
            if v=='none': continue
            kinds=set(re.findall(r'(adl-ns|adl-friend|ord)\(',v)); ud='udir=' in v
            inroot='->llvm::' in v
            shape='+'.join(sorted(kinds))+('+udir' if ud else '')
            sh='shadow' if (found and found.split('@')[0]!=ent.split('@')[0] and '<' not in ent) else ''
            note(('ROUTES',role,'spec' if spec else 'entry',shape,'found-in-root' if inroot else 'found-outside',hroot,sh),l)
        elif not tl and role=='expr' and found.startswith('llvm::') and not ent.startswith('llvm::') and how=='dflt' and '::' in ent:
            note(('expr found-through-root-shadow, no routes (non-call?)',role,spec),l)
for k,v in sorted(C.items(),key=lambda x:(str(x[0][0]),-x[1])): print(v,k); print('      ',ex[k])
