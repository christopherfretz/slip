import subprocess,re,os,datetime,collections
g=lambda *a:subprocess.run(["git",*a],capture_output=True,text=True).stdout
base="1850d76c54"
def tests(t):
    # body = text from this #[test] up to the next top-level closing brace
    out={}
    for m in re.finditer(r'^( *)#\[test\]\s*(?:(?:#\[[^\]]*\]|//[^\n]*)\s*)*fn (\w+)',t,re.M):
        e=re.compile(r'^'+m[1]+r'\}',re.M).search(t,m.end())
        out[m[2]]=t[m.start():e.end() if e else None]
    return out
own={}
for f in g("diff","--name-only",base,"HEAD").split():
    if f.endswith(".rs"):
        a,b=tests(g("show",f"HEAD:{f}")),tests(g("show",f"{base}:{f}"))
        for t in a:
            if a[t]!=b.get(t): own[t]=(f,"new" if t not in b else "changed")
cut=datetime.datetime(2026,12,24,12,50).timestamp()
ok=set();src=collections.Counter()
for root,d,fs in os.walk("$BUILD/710-scratch"):
    for x in fs:
        p=os.path.join(root,x)
        if x.endswith((".log",".out",".txt")) and os.path.getmtime(p)>cut:
            hit={m[1].split("::")[-1] for m in re.finditer(r'^test (\S+)(?: - [^.]*)? \.\.\. ok',open(p,errors='ignore').read(),re.M)}&set(own)
            ok|=hit
            if hit: src[p.replace("$BUILD/710-scratch/","")+datetime.datetime.fromtimestamp(os.path.getmtime(p)).strftime(" %H:%M")]=len(hit)
print(len(own),collections.Counter(k for _,k in own.values()));print(src)
for t,(f,k) in sorted(own.items(),key=lambda x:x[1]):
    if t not in ok: print("NOT RUN",k,f,t)
