# closure.py <build with a codemodel reply> <src>: units (relative to src) in the link closure of SupportTests and LLVMCore
import json,sys,glob,os
b,src=sys.argv[1:3]; r=b+'/.cmake/api/v1/reply/'
cm=json.load(open(glob.glob(r+'codemodel-v2-*.json')[0]))['configurations'][0]
T={t['id']:json.load(open(r+t['jsonFile'])) for t in cm['targets']}
by={t['name']:t['id'] for t in cm['targets']}
seen=set();todo=[by['SupportTests'],by['LLVMCore']]
units=set()
def link_deps(t): return [d['id'] for d in t.get('dependencies',[])]
while todo:
    i=todo.pop()
    if i in seen: continue
    seen.add(i); t=T[i]
    for s in t.get('sources',[]):
        if 'compileGroupIndex' in s:
            p=s['path'] if os.path.isabs(s['path']) else os.path.join(cm_src:=json.load(open(glob.glob(r+'codemodel-v2-*.json')[0]))['paths']['source'],s['path'])
            units.add(os.path.relpath(os.path.normpath(p),src))
    todo+=link_deps(t)
for u in sorted(units): print(u)
