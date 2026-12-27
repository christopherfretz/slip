import re,rsec2,subprocess,pathlib,json,shutil,sys,time
H=rsec2.keep({'zip','cartesian_product'})[0]; L=H.split('\n')
a=next(i for i,l in enumerate(L) if l.startswith('#ifdef __cpp_lib_ranges_cartesian_product')); b=next(i for i,l in enumerate(L) if '#endif // __cpp_lib_ranges_cartesian_product' in l)
B=pathlib.Path('$BUILD/619-scratch/t/dd'); N=[0]
def sh(x,t=60): 
    try: return subprocess.run([str(y) for y in x],cwd=B,capture_output=True,text=True,timeout=t)
    except subprocess.TimeoutExpired: return None
def test(hdr,pre=rsec2.Pre):
    N[0]+=1; shutil.rmtree(B,ignore_errors=True); [(B/d).mkdir(parents=True) for d in('s','post','dep')]
    (B/'dep/d.h').write_text(hdr); (B/'s/m.cpp').write_text('#include "d.h"\n'+pre); (B/'post/m.cpp').write_text('#include "d.h"\n'+pre.replace('legacy','acme'))
    q=sh(['clang++-19','-std=c++23','-w','-Idep','-fsyntax-only','s/m.cpp']); 
    if q is None or q.returncode: return False
    (B/'cdb.json').write_text(json.dumps([{'directory':str(B/'s'),'file':'m.cpp','arguments':['clang++','-std=c++23','-I'+str(B/'dep'),'-c','m.cpp']}])); (B/'reloc.txt').write_text('relocate legacy => :: acme\n')
    S='$BUILD/619-scratch/slip-h2'; q=sh([S,'plan','-j','1','--db','cdb.json','--store','st']); plan=next((l.split()[1] for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
    sh([S,'parse','-j','1','--plan',plan,'--store','st']); img=['--root',B/'s','--post',B/'post']
    sh([S,'declare','--plan',plan,'--store','st','--from','reloc.txt','--out','d.decl','--owned','s','--readonly','dep',*img]); sh([S,'verify','-j','1','--plan',plan,'--store','st',*img,'--declared','d.decl','--report','rep.json'])
    return (B/'rep.json').exists() and 'operands/unclaimed-name' in (B/'rep.json').read_text()
def ddmin(xs,ok):
    n=max(1,len(xs)//2)
    while True:
        i=0; hit=False
        while i<len(xs):
            c=xs[:i]+xs[i+n:]
            if ok(c): xs=c; hit=True
            else: i+=n
        if n==1 and not hit: return xs
        n=max(1,n//2)
if __name__=='__main__':
    t=time.time(); f=lambda c:test('\n'.join(L[:a]+c+L[b+1:]))
    assert f(L[a:b+1]); print('one',time.time()-t,flush=True)
    # by member: chunks between blank lines first
    ch=[]; cur=[]
    for l in L[a:b+1]:
        cur.append(l)
        if l=='': ch.append('\n'.join(cur)); cur=[]
    ch.append('\n'.join(cur))
    r=ddmin(ch,f); print('chunks',len(ch),len(r),flush=True); r=ddmin('\n'.join(r).split('\n'),f)
    pathlib.Path('$BUILD/619-scratch/dd.out').write_text('\n'.join(r)); print('\n'.join(r)); print('tests',N[0],time.time()-t)
