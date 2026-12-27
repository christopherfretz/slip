# for every program of t616: is the digest of the marked units different between the 7 and the 50 text?
import re,sys,json,subprocess,os,shutil,concurrent.futures as cf
import t616
STD=sys.argv[1]; names=sys.argv[2:] or [n for n in t616.P if not n.endswith('.r')]
S='$BUILD/616-scratch/slip-main'; R0='$BUILD/616-scratch/dg/'+STD
os.makedirs(R0,exist_ok=True)
def units(d,txt):
    os.makedirs(d,exist_ok=True); open(d+'/a.cpp','w').write(txt)
    open(d+'/c.json','w').write(json.dumps([{"directory":d,"file":"a.cpp","arguments":["clang++-19","-std="+STD,"-c","a.cpp"]}]))
    p=subprocess.run([S,'parse','--db',d+'/c.json','--store',d+'/s','-j1'],capture_output=True,text=True)
    m=re.search(r'plan\W+([0-9a-f]{16,})',p.stdout+p.stderr)
    if not m: return 'NOPLAN '+p.stdout+p.stderr
    q=subprocess.run([S,'units','--plan',m.group(1),'--store',d+'/s'],capture_output=True,text=True)
    o=q.stdout+q.stderr
    shutil.rmtree(d+'/s'); return o
def one(n):
    t=t616.P[n][1]['a.cpp']
    o=[]
    for v in ('7','50'):
        d=f'{R0}/{n.replace(".","_")}-{v}'
        tt=t.replace(t616.S,v).replace(t616.D,v)
        o.append((tt,units(d,tt)))
        for f in ('a.cpp','c.json'): os.path.exists(d+'/'+f) and os.remove(d+'/'+f)
        os.rmdir(d)
    return n,o
if __name__=='__main__':
    print(repr(t616.S),repr(t616.D))
    for n in names[:2]:
        n,o=one(n); print(n); print(o[0][1][:1500])
