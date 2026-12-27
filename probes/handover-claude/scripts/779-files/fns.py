import re,os
D='$BUILD/wt/779/crates/slip_cli/tests/migrate_run/'
pat=re.compile(r'judgments|passes\(|within\(|budget_exhausted|judge-rounds|judge_rounds')
tot=0
for f in sorted(os.listdir(D)):
    if not f.endswith('.rs'): continue
    s=open(D+f).read()
    if not pat.search(s): continue
    # helper closure: fns of the file whose body matches, then callers
    fs=[(m.group(2),m.start(),bool(m.group(1))) for m in re.finditer(r'^(#\[test\]\n(?:#\[.*\n)*)?(?:pub(?:\(.*?\))? )?fn (\w+)',s,re.M)]
    bod={n:s[a:(fs[i+1][1] if i+1<len(fs) else len(s))] for i,(n,a,t) in enumerate(fs)}
    body={n:re.sub(r'^\s*///.*$','',b,flags=re.M) for n,b in bod.items()}
    hit={n for n,b in body.items() if pat.search(b)}
    while True:
        h2=hit|{n for n,b in body.items() if any(re.search(r'\b%s\b'%x,b[b.find('{'):]) for x in hit if x!=n)}
        if h2==hit: break
        hit=h2
    for n,a,t in fs:
        if t and n in hit: print(f[:-3]+'::'+n); tot+=1
