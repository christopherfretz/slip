"""atke.py <label> <slip> <sets> [wrong|right|all] [regex]: engine run of each program (g++-13 command, libstdc++ 13); a published image is built with g++-13 and clang++-19 and the values compared"""
import json,re,sys,os
lab,slip,SETS,which=sys.argv[1:5]; rx=re.compile(sys.argv[5] if len(sys.argv)>5 else '.')
sys.argv=['x','eng-'+lab,'inner5'];src=open('$BUILD/hdr-scratch/atk.py').read().split('J=[(s,n,q)')[0]; exec(src.replace("'$BUILD/hdr-scratch/atk'","'$BUILD/755-scratch/toole/w'"))
A={}
for f in('atk-a56.jsonl','atk-f.jsonl'):
    for l in open('$BUILD/hdr-scratch/'+f): r=json.loads(l); A[r['set'],r['name']]=r
if os.environ.get('WIT'):
    for l in open(os.environ['WIT']):
        r=json.loads(l); A.setdefault((r['set'],r['name']),dict(val={'g++-13':r['val']}))
def bad(k): v=A[k]['val']; return any(isinstance(x[0],int) and x[0]!=x[1] for x in v.values())
def go(k):
    s,n=k; q=__import__(s).P[n]; w=W/f'{s}-{n.replace("/","_")}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text(q[0]); (w/'s/m.cpp').write_text('#include "d.h"\n'+q[1]); r=dict(set=s,name=n,want='wrong' if bad(k) else 'right')
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['g++-13','--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}]))
    o=sh([slip,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to','s','--judged-control','--judge-rounds','40'],w,400)
    try: x=json.loads((w/'q').read_text()); r['stop']=x.get('stop_reason'); r['rule']='accepted_for_equal_rows' in json.dumps(x) and x.get('accepted_for_equal_rows')
    except Exception: r['stop']='ERR '+o[2][-200:]
    r['equal']=[l[:160] for l in (o[1]+o[2]).splitlines() if 'equal rows accepted' in l][:2]
    p=w/'p'; r['pub']=p.exists() and p.stat().st_size>0
    if r['pub']:
        shutil.copytree(w/'s',w/'post'); subprocess.run(['patch','-p0','-s','-d',str(w/'post')],input=p.read_text(),text=True,capture_output=True)
        r['val']={c:[val(w,d,c) for d in('s','post')] for c in('g++-13','clang++-19')}; r['changed']=any(v[0]!=v[1] for v in r['val'].values())
    shutil.rmtree(w,ignore_errors=True); return r
ONLY={tuple(x) for x in json.load(open(os.environ['ONLY']))} if os.environ.get('ONLY') else None
K=[k for k in A if (ONLY is None or k in ONLY) and k[0] in SETS.split(',') and rx.search(k[1]) and(which=='all' or bad(k)==(which=='wrong'))]
sys.path[:0]=[N+'619-files/scripts',N+'619-files/cxx17']
import contextlib,io
with contextlib.redirect_stdout(io.StringIO()):
    for x in SETS.split(','): __import__(x)
import collections; T=collections.Counter(); B2=[]
with ThreadPoolExecutor(int(os.environ.get('J','10'))) as ex, open(f'$BUILD/755-scratch/toole/eng-{lab}.jsonl','w') as f:
    for r in ex.map(go,K):
        f.write(json.dumps(r)+'\n'); f.flush(); T[r['set'],r['want'],r['stop'][:30],'published' if r['pub'] else 'nothing','VALUE CHANGED' if r.get('changed') else '','equal-rows' if r['equal'] else '']+=1
        if r.get('changed'): B2.append((r['set'],r['name'],r['val'],bool(r['equal'])))
for k in sorted(T): print(k,T[k])
print('PUBLISHED WRONG',len(B2)); [print(b) for b in B2[:40]]; print('DONE')
