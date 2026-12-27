import subprocess,os,json,shutil,itertools,sys
from concurrent.futures import ThreadPoolExecutor
B={'453':'$BUILD/target/622/release/slip','738':'$BUILD/target/738/release/slip'}
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def decl(ns,v): t='extern "C" int c(int = %d);'%v; return t+'\n' if ns=='' else 'namespace %s { %s }\n'%(ns,t)
NS=[('legacy','other'),('legacy::a','legacy::b'),('legacy','legacy::b'),('legacy','acme'),('legacy','')]
def programs():
    for (n1,n2),d2,df,use in itertools.product(NS,('own','dep'),('root','one','two','body'),('qual','unqual','dir','udecl','tmpl')):
        q=lambda n:'::'+n+'::c()' if n else '::c()'
        body={'root':'extern "C" int c(int a) { return a; }\n','one':'namespace %s { extern "C" int c(int a) { return a; } }\n'%n1,
              'two':('namespace %s { extern "C" int c(int a) { return a; } }\n'%n2 if n2 else 'extern "C" int c(int a) { return a; }\n'),
              'body':'namespace %s { int c(int a) { return a; } }\n'%n1}[df]
        o2='namespace %s { int g2() { return c(); } }\n'%n2 if n2 else 'int g2() { return c(); }\n'
        if n2=='acme' and use!='qual': o2='int g2() { return acme::c(); }\n'
        g='%s::g1'%n1; h=(n2+'::g2') if (n2 and n2!='acme') else '::g2'
        uses={'qual':'namespace legacy { int o() { return %s * 10 + %s; } }\n'%(q(n1),q(n2)),
              'unqual':'namespace %s { int g1() { return c(); } }\n'%n1+o2+'namespace legacy { int o() { return ::%s() * 10 + %s(); } }\n'%(g,'::'+h.lstrip(':')),
              'dir':'namespace legacy { int o() { int r; { using namespace %s; r = c() * 10; } return r + %s; } }\n'%(n1,q(n2)),
              'udecl':'namespace legacy { int o() { int r; { using ::%s::c; r = c() * 10; } { using %s; r += c(); } return r; } }\n'%(n1,('::'+n2+'::c') if n2 else '::c'),
              'tmpl':'namespace legacy { template <class T> int t(T) { return %s * 10 + %s; } int o() { return t(1); } }\n'%(q(n1),q(n2))}[use]
        dep='#pragma once\n'+(decl(n2,7) if d2=='dep' else ''); own='#pragma once\n#include "dep/d.h"\n'+decl(n1,5)+(decl(n2,7) if d2=='own' else '')+'namespace legacy { int o(); }\n'
        yield '%s+%s/%s/%s/%s'%(n1,n2 or 'root',d2,df,use),{'dep/d.h':dep,'own/own.h':own,'own/m.cpp':'#include "own/own.h"\nint main() { return legacy::o(); }\n','own/b.cpp':'#include "own/own.h"\n'+body+uses}
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13','g++-14'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/m.cpp',d+'/own/b.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'E')
    return o
def go(a):
    n,fs,s=a; out=[]
    for m in M:
        for b in B:
            d='$BUILD/scratch/w738d/w/%s-%s-%s-%s'%(s,n.replace('/','_').replace('::','.'),b,m); shutil.rmtree(d,ignore_errors=True)
            for f,t in fs.items(): os.makedirs(os.path.dirname(d+'/'+f),exist_ok=True); open(d+'/'+f,'w').write(t)
            if not out:
                v=val(d,s)
                if v[0]=='E': return [(s,n,'-','-',v,None,'no program')]
            json.dump([{'directory':d,'file':d+'/own/'+f,'arguments':['clang++-19','-std='+s,'-I'+d,'-c',d+'/own/'+f]} for f in('m.cpp','b.cpp')],open(d+'/cdb.json','w'))
            subprocess.run([B[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','1','--patch','p','--summary','q','--relative-to',d,*M[m]],cwd=d,env=env,capture_output=True)
            p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')).get('stop_reason') if os.path.exists(d+'/q') else 'none'
            af=None
            if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,s)
            out.append((s,n,m,b,v,af,q))
            shutil.rmtree(d+'/st',ignore_errors=True)
    return out
if __name__=='__main__':
    P=dict(programs()); std=sys.argv[1]; sel=[l.strip() for l in open(sys.argv[2])] if len(sys.argv)>2 else P
    n=wrong=0; new=[]; lost=[]; pub={}
    with ThreadPoolExecutor(8) as ex, open('grid-%s.jsonl'%std,'w') as fo:
        for rs in ex.map(go,[(k,P[k],std) for k in sel]):
            st={}
            for r in rs:
                fo.write(json.dumps(r)+'\n'); fo.flush()
                if r[6]=='no program': continue
                n+=1; st[r[2],r[3]]=r[5]
                if r[5] and r[5]!=r[4]: wrong+=1; print('WRONG',r,flush=True)
            for m in M:
                if ('%s'%m,'738') in st:
                    a,b=st[m,'453'],st[m,'738']
                    if b and not a: new.append((rs[0][1],m))
                    if a and not b: lost.append((rs[0][1],m))
    print(std,'cells',n,'wrong',wrong,'new',len(new),'lost',len(lost)); open('new-%s.txt'%std,'w').write('\n'.join(sorted({x[0] for x in new}))+'\n'); print(*new,sep='\n'); print('LOST',*lost,sep='\n')
