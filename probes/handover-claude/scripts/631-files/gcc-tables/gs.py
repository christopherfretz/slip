import json,subprocess,re,os,sys,concurrent.futures as F
B='$BUILD/651-scratch/'; O='$BUILD/scratch/gccstarts/'
INIT=re.compile(r'^(_GLOBAL__(sub_)?[ID].*|_Z\d+__static_initialization_and_destruction_\d+.*|_*cxx_global_var_init.*|_*cxx_global_array_dtor.*|__tls_init|_ZTH.*|__tcf_\d+.*)$')
LAB=re.compile(r'^([A-Za-z_$][\w$.]*):')
REF=re.compile(r'(?:^|[\s,$+(*])(?:-?\d+\+)?([A-Za-z_][\w$.]*)(?:@(GOTPCREL|tlsgd|tlsld|dtpoff|tpoff|GOTTPOFF|gottpoff))?(?:[+-]\d+)*(?=[(,\s)]|$)')
def scan(path):
    typ={};comm=set();labels=set();arr=[];sec=''
    ref={};tls=set();guard=set();fn=None;reg={};nfn=0;lcl=set()
    def put(s,k): ref.setdefault(s,set()).add(k)
    for l in open(path,errors='replace'):
        m=LAB.match(l)
        if m:
            labels.add(m[1]); fn=m[1] if INIT.match(m[1]) else None; nfn+=bool(fn); reg={}; continue
        s=l.split('#')[0].strip() if '"' not in l else l.strip()
        if not s: continue
        if s[0]=='.':
            if s.startswith('.type'):
                m=re.match(r'\.type\s+([^\s,]+)\s*,\s*[@%"]*(\w+)',s)
                if m: typ[m[1]]=m[2]
            elif s.startswith(('.comm','.lcomm')): comm.add(re.split(r'[\s,]+',s)[1])
            elif s.startswith('.local'): lcl.add(s.split()[1])
            elif s.startswith(('.section','.text','.data','.bss')): sec=s
            elif s.startswith('.quad') and ('.init_array' in sec or '.ctors' in sec): arr.append((sec[:60],s.split()[1]))
            elif s.startswith('.quad') and ('.fini_array' in sec or '.dtors' in sec): arr.append(('fini',s.split()[1]))
        for g in re.findall(r'_ZGV[\w$.]+',s): guard.add(g)
        if not fn or s[0]=='.': continue
        p=s.split(None,1); op=p[0]; a=p[1] if len(p)>1 else ''
        def symof(x):
            m=re.match(r'^(?:-?\d+\+)?\$?([A-Za-z_][\w$.]*)(@\w+)?(?:[+-]\d+)*(\(%rip\))?$',x.strip()); return m[1] if m and not x.strip().startswith('%') else None
        if op.startswith(('call','jmp')) :
            if op.startswith('call'):
                t=a.replace('@PLT','').lstrip('*')
                if 'atexit' in t:
                    if reg.get('%rsi'): put(reg['%rsi'],'atexit')
                elif reg.get('%rdi'): put(reg['%rdi'],'arg0')
                for r in('%rax','%rcx','%rdx','%rsi','%rdi','%r8','%r9','%r10','%r11'): reg.pop(r,None)
            continue
        for g in re.findall(r'([A-Za-z_][\w$.]*)@(?:tls|tpoff|dtpoff|gottpoff|TLS|GOTTPOFF)',s): tls.add(g)
        ops=[x for x in re.split(r',(?![^(]*\))',a)]; ops=[x.strip() for x in ops]
        for x in ops:
            q=symof(x)
            if q: put(q,'ref')
        if len(ops)>=1 and op.startswith(('mov','lea','set','add','sub','xor','or','and','inc','dec','stos')):
            d=ops[-1]; sr=ops[0]; q=symof(d)
            if q and '(%rip)' in d: put(q,'store')
            m=re.match(r'^-?\d*\((%\w+)[^)]*\)$',d)
            if m and m[1] not in('%rbp','%rsp') and reg.get(m[1]): put(reg[m[1]],'store')
            key=d if d.startswith('%') or re.match(r'^-?\d*\(%r[bs]p\)$',d) else None
            if key:
                q=symof(sr); v=None
                if op.startswith('lea') and q: v=q
                elif op.startswith('mov') and q and '@GOT' in sr: v=q
                elif op.startswith('mov') and sr.startswith('$') and q: v=q
                elif op.startswith('mov') and sr in reg: v=reg[sr]
                elif op.startswith('lea') and (m:=re.match(r'^-?\d*\((%\w+)[^)]*\)$',sr)): v=reg.get(m[1])
                elif op.startswith(('add','sub')): v=reg.get(key)
                reg.pop(key,None)
                if v: reg[key]=v
    isobj=lambda s:(s in comm or (s in labels and typ.get(s,'').endswith('object'))) and not re.match(r'(_ZT[VISTC]|_ZGV|_ZGR|DW\.|\.L|__dso|_ZTH)',s)
    refs={s:sorted(k) for s,k in ref.items() if isobj(s)}
    return dict(refs=refs,tls=sorted(tls),guard=sorted(guard),array=arr,nfn=nfn,objs=sorted(s for s in (comm|{x for x,t in typ.items() if t.endswith('object') and x in labels}) if isobj(s) and s.startswith('_Z')))
def flags(e):
    a=e.get('arguments') or e['command'].split(); keep=[];k=1
    while k<len(a):
        x=a[k]
        if x in('-isystem','-include','-I','-D','-iquote'): keep+=a[k:k+2]; k+=2; continue
        if x[:2] in('-I','-D','-U') or x.startswith(('-isystem','-fno-rtti','-fno-exceptions','-fvisibility','-fPIC')): keep.append(x)
        k+=1
    return keep
def one(j):
    c,i,e,src,std=j; stem=f'{O}w/{i}.{c}'
    r=subprocess.run(['nice','-n','10',c,*flags(e),'-w','-std=c++'+std,'-O0','-S',src or e['file'],'-o',stem+'.s'],cwd=e['directory'],capture_output=True,text=True)
    res=dict(file=e['file'],i=i,cc=c,rc=r.returncode)
    if r.returncode: res['err']=next((l for l in r.stderr.splitlines() if 'error' in l),r.stderr[:200])[:400]
    else:
        try: res.update(scan(stem+'.s'))
        except Exception as x: res['rc']=-99; res['err']='scan: '+repr(x)
    if os.path.exists(stem+'.s') and not str(i).startswith('keep'): os.remove(stem+'.s')
    return res
if __name__=='__main__':
    os.makedirs(O+'w',exist_ok=True); out,ccs=sys.argv[1],sys.argv[2].split(',')
    db=json.load(open(B+'all17.19.json')); ids=[int(x) for x in sys.argv[3].split(',')] if len(sys.argv)>3 else range(len(db))
    jobs=[(c,i,db[i],None,'17') for i in ids for c in ccs]
    with open(O+out,'w') as f, F.ThreadPoolExecutor(5) as p:
        for r in p.map(one,jobs): f.write(json.dumps(r)+'\n'); f.flush()
        f.write('"ALL END"\n')
