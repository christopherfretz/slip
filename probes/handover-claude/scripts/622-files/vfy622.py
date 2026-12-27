"""vfy622.py <slip> <image tag> <out tag> [std] : `slip verify` of every image another run published (its declared
file, its patched tree), with this binary. Prints verdict, kept lines, the rows, and the image's values."""
import json,sys,os,subprocess,shutil
from concurrent.futures import ThreadPoolExecutor
S='$BUILD/622-scratch/'; B,T,O=sys.argv[1:4]; std=sys.argv[4] if len(sys.argv)>4 else '20'
R=[json.loads(l) for l in open(S+T+'.jsonl')]
def one(d):
    n=f"{d['case']}-{d['std']}-{d['mode']}"; D=f'{S}p-{T}/{n}'
    if str(d['std'])!=std or not d['after'] or not os.path.isdir(D+'/img/src'): return None
    W=f'{S}vfy-{O}/{n}'; shutil.rmtree(W,ignore_errors=True); os.makedirs(W)
    p=subprocess.run([B,'parse','--db',D+'/compile_commands.json','--store',W+'/st','--owned',D+'/src','--readonly',D+'/src/dep','-j','1'],capture_output=True,text=True)
    P=[l[5:] for l in p.stdout.splitlines() if l.startswith('plan ')]
    if not P: return n,d,'NOPLAN',p.stderr[:200]
    v=subprocess.run([B,'verify','--plan',P[0],'--store',W+'/st','--declared',D+'/d.decl','--root',D+'/src','--post',D+'/img/src','-j','1','--findings','20','--report',W+'/r.json'],capture_output=True,text=True)
    keep=[l for l in v.stdout.splitlines() if l.split(' ')[0] in('verdict','changed','direct','kept_via','kept','added','removed','affected','relaxed','affected') or 'verdict' in l]
    return n,d,[l for l in keep if 'verdict' in l][-1:] or v.stderr[:200],keep
with ThreadPoolExecutor(6) as ex:
    for r in ex.map(one,R):
        if not r: continue
        n,d,v,k=r; b,a=d['before'],d['after']; wrong=any(str(a[c])!=str(b[c]) for c in ('clang19','gcc14') if c in a)
        print('WRONG' if wrong else 'right',n,v,[l[:110] for l in k if 'verdict' not in l][:4],flush=True)
