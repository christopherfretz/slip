import json,subprocess,os,re,sys,concurrent.futures as F
O='$BUILD/765-scratch/st'; K='$BUILD/765-scratch/cl/kiln-bin'
d=json.load(open('$BUILD/f7/c2/s104.json'))
RT=len(sys.argv)>2 and sys.argv[2]=='rtti'; P='r' if RT else ''
def one(j):
    n,side,who=j; e=d[n]; a=[];sk=0; w0=e.get('arguments') or e['command'].split()
    out=f'{O}/{P}{side}/{n}.s' if who=='c' else f'{O}/{P}k{side}/{n}.txt'
    if os.path.exists(out): return (n,side,0,'')
    for w in w0[1:]:
        if sk: sk=0; continue
        if w=='-o': sk=1; continue
        if w=='-c' or w.startswith('-W') or RT and w=='-fno-rtti': continue
        a.append('-O0' if who=='k' and w=='-O3' else w)
    if side=='i': a+=['-ivfsoverlay',O+'/ov.json']
    if who=='c':
        p=subprocess.run([w0[0]]+a+['-S','-w','-o',out+'.tmp'],cwd=e['directory'],capture_output=True,text=True)
        if p.returncode==0: os.rename(out+'.tmp',out)
    else:
        ll=f'{O}/{P}k{side}/{n}.ll'
        p=subprocess.run([K,'-x','c++']+a+['-S','-emit-llvm','-w','-o',ll],cwd=e['directory'],capture_output=True,text=True)
        if os.path.exists(ll): open(out,'w').write('\n'.join(sorted(set(re.findall(r'@"?([\w.$]+)',open(ll,errors='replace').read()))))); os.remove(ll)
    return (n,side+who,p.returncode,p.stderr[:300] if not os.path.exists(out) else '')
for x in 's','i','ks','ki': os.makedirs(f'{O}/{P}{x}',exist_ok=True)
with F.ThreadPoolExecutor(int(sys.argv[1])) as x:
    for r in x.map(one,[(n,s,w) for n in range(len(d)) for w in 'ck' for s in 'si']):
        if r[3]: print(r,flush=True)
print('STDONE',len(d))
