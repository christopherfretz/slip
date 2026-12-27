# every construction site of slip_digest::Cause outside tests, with enclosing fn and the string
import re,sys,glob,os,json
R='$BUILD/wt/616/crates/slip_digest/src/'
out=[]
for f in sorted(glob.glob(R+'**/*.rs',recursive=True)):
    rel=f[len(R):]
    if rel.endswith('tests.rs'): continue
    src=open(f).read()
    cut=re.search(r'#\[cfg\(test\)\]\s*mod tests \{',src)
    if cut: src=src[:cut.start()]
    # strip comments, keep lines
    s=re.sub(r'//[^\n]*',lambda m:' '*len(m.group()),src)
    fns=[(m.start(),m.group(1)) for m in re.finditer(r'\bfn (\w+)',s)]
    for m in re.finditer(r'Cause::(Unsupported|Unaccounted|Error|Collision|UndeclaredLocal|VisibilityByUse|Pending)\b\s*(\(\s*([^)]*)\))?',s):
        line=s.count('\n',0,m.start())+1
        fn=[n for p,n in fns if p<m.start()]
        ctx=s[s.rfind('\n',0,m.start())+1:s.find('\n',m.end())].strip()
        out.append((m.group(1),(m.group(3) or '').strip(),rel,line,fn[-1] if fn else '-',ctx))
json.dump(out,open('$BUILD/616-scratch/cons.json','w'),indent=0)
lit=[o for o in out if o[1].startswith('"')]
non=[o for o in out if not o[1].startswith('"')]
print(len(out),'sites;',len(lit),'literal;',len({(o[0],o[1]) for o in lit}),'distinct literal')
for o in non: print(o)
