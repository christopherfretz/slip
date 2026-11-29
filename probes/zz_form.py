import os,re,sys
M='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b/tests/transform/migrate'
cases=[l.strip() for l in open('cases.txt') if l.strip()]
for c in cases:
    d=os.path.join(M,c); issues=[]
    for r,_,fs in os.walk(d):
        for f in fs:
            p=os.path.join(r,f); rel=os.path.relpath(p,d)
            if rel.endswith(('.cpp','.h','.hpp','.inc')):
                n=sum(1 for _ in open(p))
                if n>80: issues.append(f'{rel} {n} lines')
                if '#include <' in open(p).read(): issues.append(f'{rel} system include')
    w=os.path.join(d,'why.md')
    if not os.path.exists(w): issues.append('no why.md')
    else:
        n=len([l for l in open(w)])
        if not 3<=n<=10: issues.append(f'why.md {n} lines')
        wt=open(w).read()
    t=open(os.path.join(d,'test.txt')).read()
    if 'run: migrate --from legacy --to acme' not in t: issues.append('run line')
    if not re.search(r'^xfail: needs M4-',t,re.M): issues.append('no xfail')
    specs=re.findall(r'^spec: (.*)$',t,re.M)
    if not specs: issues.append('no spec')
    st=re.search(r'^state: (\S+)',t,re.M); st=st.group(1) if st else None
    has_post=os.path.isdir(os.path.join(d,'post')); exp=os.path.join(d,'expect.txt')
    e=open(exp).read() if os.path.exists(exp) else None
    if st=='refused':
        if has_post: issues.append('refused with post/')
        if not e or not re.fullmatch(r'(refuse\([a-z_]+\) \S+:\d+:\d+ pin (none|[^\n]+)\n)+',e): issues.append(f'expect form {e!r}')
        if e and not re.search(r'(naive|wrong edit|would|break)',wt,re.I): issues.append('why.md: no wrong-edit statement')
        if e and not re.search(r'post: none',t): issues.append('refused, no "post: none" in test.txt')
    # sec cited in why but not in spec lines
    ws=set(re.findall(r'§\s?(\d+(?:\.\d+)?)',wt)) if os.path.exists(w) else set()
    ts=set(re.findall(r'§(\d+(?:\.\d+)?)',' '.join(specs)))
    miss=sorted(s for s in ws if s not in ts and not any(x.startswith(s+'.') or s.startswith(x+'.') for x in ts))
    if miss: issues.append('why § not in spec: '+','.join(miss))
    if issues: print(c,'|',st,'|','; '.join(issues))
