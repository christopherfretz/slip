# image104.py <mode opt|plain> <jobs> [file ...]: raw.py on source.s and image.s of the trial's commands. The image is a clang
# -ivfsoverlay of the patched files (img/) over the source tree, so the command stays as it is but for -S.
import json,os,re,shlex,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
H='$BUILD/784-scratch/'; C='$BUILD/corpus/llvm/'; RAW=H+'raw2.py'
mode,jobs,want=sys.argv[1],int(sys.argv[2]),sys.argv[3:]
fs=[os.path.relpath(os.path.join(d,f),H+'img') for d,_,n in os.walk(H+'img') for f in n]
json.dump({'version':0,'case-sensitive':'true','use-external-names':False,'roots':[{'type':'file','name':C+f,'external-contents':H+'img/'+f} for f in sorted(fs)]},open(H+'ov.json','w'))
D=[x for x in json.load(open('$BUILD/f7/c2/s104.json')) if not want or os.path.basename(x['file']) in want]
def one(x):
    b=os.path.basename(x['file']); a=shlex.split(x['command']); i=a.index('-o'); del a[i:i+2]; a[a.index('-c')]='-S'; o={}
    if mode=='plain': a+=['-Xclang','-disable-llvm-passes']
    for t,e in(('source',[]),('image',['-ivfsoverlay',H+'ov.json'])):
        o[t]=f'{H}{mode}-{b}-{t}.s'; p=subprocess.run(['nice','-n','10']+a+e+['-w','-o',o[t]],cwd=x['directory'],capture_output=True,text=True,errors='replace')
        if p.returncode: return b,t+' FAILED '+p.stderr[:300]
    p=subprocess.run(['nice','-n','10','python3','-I',RAW,o['source'],o['image']],capture_output=True,text=True,errors='replace')
    for f in o.values(): os.remove(f)
    return b,p.stdout+p.stderr
out=open(f'{H}{mode}{"-two" if want else ""}.out','w')
with ThreadPoolExecutor(jobs) as ex:
    for b,t in ex.map(one,D): out.write(f'#### {b}\n{t}\n'); out.flush()
