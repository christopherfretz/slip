import sys,subprocess,json,os
from concurrent.futures import ThreadPoolExecutor
S='$BUILD/target/main/release/slip'; H=('/ScopedPrinter.h','/lib/TableGen/TGParser.h','/lib/Remarks/BitstreamRemarkParser.h')
fs=[os.path.join(d,f) for d,_,x in os.walk('parse23b/store/shards') for f in x]
def one(f):
    s=json.loads(subprocess.run([S,'dump',f],capture_output=True,text=True).stdout)['sections']
    p=[i['path'] for i in s['inputs']]
    return [q for q in p if q.endswith(('.cpp','.cc','.c'))] if any(q.endswith(H) for q in p) else []
r=set()
with ThreadPoolExecutor(4) as e:
    for x in e.map(one,fs): r.update(x)
P='$BUILD/corpus/llvm/src'; N='$BUILD/619c/cxx23/corpus/llvm/src'
d=[e for e in json.load(open('parse23b/db.json')) if e['file'] in r]
json.dump(json.loads(json.dumps(d).replace(P,N)),open('parse23d/db.json','w')); print(len(r),len(d)); print(*sorted(os.path.relpath(x,P) for x in r))
