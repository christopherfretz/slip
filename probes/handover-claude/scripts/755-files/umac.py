import json,os,re,shutil,subprocess,sys
W='$BUILD/755-scratch/umac/'; SLIP='$BUILD/764-scratch/slip-main-daaebf90b6'; CC=['clang++-19','g++-13','g++-14']
E={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; E['SLIP_HARNESS']='1'
X='#pragma once\nnamespace legacy { struct X { int v = 1; }; inline int g(int i) { return i; } }\n'
P={'object-like':(X+'#define MAKE_X legacy::X{}\n','return MAKE_X.v;'),
 'function-like':(X+'#define CALL_G(i) legacy::g(i)\n','return CALL_G(1);'),
 'opens':(X+'#define TRAIT(T) namespace legacy { inline int of(T) { return 1; } }\n',None),
 'inactive branch':(X+'#ifdef CHECKED\n#define CALL_G(i) legacy::g(i)\n#else\n#define CALL_G(i) (i)\n#endif\n','return CALL_G(1);'),
 'inactive, never used':(X+'#ifdef CHECKED\n#define CALL_G(i) legacy::g(i)\n#endif\n','return CALL_G(1);')}
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
def call(*a,**k): return subprocess.run([str(x) for x in a],capture_output=True,text=True,errors='replace',**k)
def where(o,n,p=''):
    if isinstance(o,dict):
        for k,v in o.items():
            if n in k: yield p+'/'+k
            yield from where(v,n,p+'/'+k)
    elif isinstance(o,list):
        for v in o: yield from where(v,n,p+'[]')
    elif isinstance(o,str) and n in o: yield p
for n,(h,use) in P.items():
  for std in sys.argv[1].split(','):
    for m,a in M.items():
      for cw in(['--closed-world'],[]):
        r=W+re.sub(r'\W+','-',n)+f'-{std}-{m}-{"cw" if cw else "open"}'
        if os.path.exists(r): shutil.rmtree(r)
        s=r+'/src'; os.makedirs(s); open(s+'/own.h','w').write(h); active=n=='inactive branch'
        open(s+'/m.cpp','w').write('#include "own.h"\nint main() { return legacy::X{}.v'+(' * CALL_G(1)' if active else '')+'; }\n')
        json.dump([{'directory':s,'file':s+'/m.cpp','arguments':['clang++-19','-std=c++'+std,'-I'+s,'-c',s+'/m.cpp']}],open(r+'/db.json','w'))
        c=call(SLIP,'migrate','run','--from','legacy','--to','acme','-j','1',*cw,*a,'--db',r+'/db.json','--owned',s,'--store',r+'/st','--summary',r+'/q','--relative-to',s,'--patch',r+'/p',env=E,cwd=r)
        q=json.load(open(r+'/q')) if os.path.exists(r+'/q') else {}
        name=re.search(r'#define (\w+)',h)[1]; pub=os.path.exists(r+'/p') and os.path.getsize(r+'/p')>0
        out=f"{n:21} {std} {m:8} {'closed' if cw else 'open  '} {q.get('stop_reason')} mv{len(q.get('sides',{}).get('movers',[]))} "
        if pub:
            i=r+'/img'; shutil.copytree(s,i); assert call('patch','-s','-p0','-i',r+'/p',cwd=i).returncode==0
            left=re.findall(r'#define.*',open(i+'/own.h').read()); 
            t=open(s+'/m.cpp').read()
            user='#include "own.h"\n'+('TRAIT(int)\nint main() { return 1; }\n' if not use else 'int main() { '+use+' }\n')
            fl=['-DCHECKED'] if 'inactive' in n else []
            def val(d):
                open(r+'/u.cpp','w').write(user); v=[]
                for k in CC:
                    z=call(k,'-std=c++'+std,'-w',*fl,'-I'+d,r+'/u.cpp','-o',r+'/u'); v.append(str(call(r+'/u').returncode) if z.returncode==0 else 'nocompile')
                return '/'.join(sorted(set(v)))
            slice_='/'.join(sorted({'ok' if call(k,'-std=c++'+std,'-w','-I'+i,'-c',i+'/m.cpp','-o',r+'/m.o').returncode==0 else 'BAD' for k in CC}))
            out+=f"PUBLISHED slice {slice_}; new user {val(s)} -> {val(i)}; body {'legacy kept' if 'legacy' in left[0] else 'rewritten'}"
        else: out+='nothing'
        defs=[(x['name'],x['reason']) for z in q.get('rounds',[]) for x in (z.get('site_ladders') or {}).get('macro_definitions',[])]
        txt=[l for l in (c.stdout+c.stderr).splitlines() if name in l or 'macro' in l]
        out+=f"; summary {sorted(set(where(q,name)))} {defs}; text {txt or 'silent'}"
        print(out,flush=True)
        shutil.rmtree(r+'/st',ignore_errors=True)
