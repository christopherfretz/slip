"""predict.py: the narrower rule's answer for each attack program, from its database and files (attack.py's work directories, c++20)."""
import json,os,re,sys,glob
src=open('$BUILD/707-scratch/reach.py').read().split('def owner')[0]; exec(src)
def main(w):
    db=json.load(open(w+'/cdb.json')); S=w+'/src'; own=os.path.realpath(S+'/code'); refused='-imacros' in json.dumps(db)
    D=dirs([e for e in db if '-imacros' not in json.dumps(e)])
    owned=lambda p: os.path.isfile(p) and os.path.realpath(p).startswith(own+'/')
    out=[]
    for r,_,fs in os.walk(S):
        for f in fs:
            h=os.path.join(r,f)
            if os.path.islink(h) or os.path.realpath(h).startswith(own+'/') or not f.endswith('.h'): continue
            for l,t in enumerate(open(h),1):
                m=re.match(r'\s*#\s*(include|include_next|embed)\s+(["<])([^">]+)',t)
                if not m: continue
                q,n=m[2]=='"',m[3]; hit=[os.path.relpath(d,S) for d in D if owned(d+'/'+n)]
                sw=[os.path.relpath(e,S) for d in D if h.startswith(d+'/') for e in D if q and e!=d and owned(os.path.join(e,os.path.dirname(h[len(d)+1:]),n))]
                out.append(f'{os.path.relpath(h,S)}:{l} {q and chr(34) or "<"}{n}: '+(f'reached through {hit}' if hit else f'only below another directory {sw}' if sw else 'NOT reached'))
    print(os.path.basename(w)[5:-20].ljust(44),'; '.join(out),'| an entry is left out, its directories are not in the plan' if refused else '')
for w in sorted(glob.glob('$BUILD/707-scratch/w-attack/w242_*_c__20_engine_False')): main(w)
