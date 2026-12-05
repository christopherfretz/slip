import re, subprocess, sys, collections
root = sys.argv[1]
files = subprocess.run(['git','-C',root,'ls-files','*.rs'],capture_output=True,text=True).stdout.split()
files = [f for f in files if ('/tests/' in f or f.startswith('tests/')) and 'zz_' not in f]
fnre = re.compile(r'\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*(<[^{;]*?>)?\s*\(')
def strip(t):
    # blank out comments and strings roughly
    t=re.sub(r'//[^\n]*', lambda m:' '*len(m.group()), t)
    t=re.sub(r'"(?:\\.|[^"\\])*"', lambda m:'"'+re.sub(r'[^\n]',' ',m.group()[1:-1])+'"', t)
    return t
def bodies(t):
    for m in fnre.finditer(t):
        i=m.end(); depth=1
        while i<len(t) and depth:
            if t[i]=='(': depth+=1
            elif t[i]==')': depth-=1
            i+=1
        j=i
        while j<len(t) and t[j] not in '{;': j+=1
        if j>=len(t) or t[j]==';': continue
        sig=t[i:j]; k=j; d=0
        while k<len(t):
            c=t[k]
            if c=='{': d+=1
            elif c=='}':
                d-=1
                if d==0: break
            k+=1
        line=t.count('\n',0,m.start())+1
        yield m.group(1), sig, t[j:k+1], line, t[max(0,m.start()-300):m.start()]
src={f:strip(open(f'{root}/{f}',errors='replace').read()) for f in files}
# owner types: structs with a field mentioning Scratch, transitively
owners=set(['Scratch'])
structre=re.compile(r'\bstruct\s+([A-Z]\w*)[^;{(]*([({][^}]*?[)}])', re.S)
for _ in range(4):
    for f,t in src.items():
        for m in structre.finditer(t):
            if any(re.search(r'\b'+o+r'\b', m.group(2)) for o in owners): owners.add(m.group(1))
owners -= {'Self'}
# helpers returning an owner, by file and globally
helpers=collections.defaultdict(set)
for f,t in src.items():
    for name,sig,body,line,pre in bodies(t):
        ret=sig.split('->',1)[1] if '->' in sig else ''
        if any(re.search(r'\b'+o+r'\b', ret) for o in owners): helpers[f].add(name)
glob=set().union(*helpers.values())
common_names={n for n in glob if sum(n in h for h in helpers.values())>=1}
bad={'new','path','run','with','build','root','dir','map','job','one','case','tree','file'}
ownre='|'.join(sorted(owners))
for f,t in sorted(src.items()):
    local=helpers[f]-bad
    for name,sig,body,line,pre in bodies(t):
        if re.search(r'#\[test\]\s*(#\[[^\]]*\]\s*)*$', pre): continue
        ret=sig.split('->',1)[1].strip() if '->' in sig else '()'
        if ret=='()' : continue
        if re.search(r'\b('+ownre+r'|Self|R|T)\b', ret): continue
        hits=set()
        for m in re.finditer(r'(?<![.\w])(?:(\w+)::)?(\w+)\s*\(', body):
            q,n=m.group(1),m.group(2)
            if q in owners and n.startswith(('new','from','in_','build','try_build','with')): hits.add(f'{q}::{n}')
            elif q is None and n in local: hits.add(n)
        if hits: print(f'{f}:{line}: {name} -> {ret[:60]}  via {sorted(hits)[:4]}')
print('owners:',sorted(owners),file=sys.stderr)
