# syntax.py <db> <src prefix> <units file or ''> <out dir>: writes a Makefile that runs each entry's own command with -fsyntax-only
import json,sys,shlex,os,re
db,src,units,out=sys.argv[1:5]
os.makedirs(out,exist_ok=True)
want=set(open(units).read().split()) if units else None
rules=[];names=[]
for e in json.load(open(db)):
    rel=os.path.relpath(e['file'],src)
    if want is not None and rel not in want: continue
    if want is None and not ('llvm/lib/Support/' in rel or 'llvm/lib/Demangle/' in rel): continue
    if not e['file'].endswith(('.cpp','.cc','.cxx','.c')): continue
    a=shlex.split(e['command']); i=a.index('-o'); del a[i:i+2]
    a.remove('-c'); n=re.sub(r'[^A-Za-z0-9.]','_',e.get('output',rel))
    names.append(n+'.ok')
    cmd=' '.join(shlex.quote(x).replace('$','$$') for x in a)
    rules.append(f"{n}.ok:\n\t@cd {e['directory']} && if {cmd} -fsyntax-only -w >{out}/{n}.err 2>&1; then touch {out}/$@; else echo FAIL {rel}; false; fi\n")
open(out+'/Makefile','w').write('.PHONY: all\nall: '+' '.join(names)+'\n\n'+'\n'.join(rules))
print(len(names),'entries')
