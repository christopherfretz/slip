# The shape of PtrToIntOperator: friend of a class declared in no file (G) + friend of a class that stays (K). Engine, three standards.
import json,pathlib,subprocess,sys,os,shutil,re
W=pathlib.Path(__file__).resolve().parent; SLIP=sys.argv[1]; ALL='EnclosingClass,Ordinary,InnermostNamespace'
only=sys.argv[2] if len(sys.argv)>2 else ''
OP='''#pragma once
#include "../dep/dep.h"
namespace legacy {
class Value { public: int n = 7; };
template <class Sub, int Opc> class Concrete : public Value { public: static constexpr int code = Opc; };
template <class T> struct Traits { static int n() { return 0; } };
class K;
%(before)sclass P : public Concrete<Value, 48> {
  friend class G;
  friend class %(k)s;
  int secret = 7;
public:
  int get() const { return secret; }
};
template <> struct Traits<P> { static int n() { return 0; } };
%(after)sclass K { public: static int read(const P &p) { return p.secret; } };
}
'''
Q='class Q { friend class G; int q = 0; public: int get() const { return q; } };\n'
def prog(second,k,where):
    dep='#pragma once\nnamespace legacy {\nclass Seed { friend class K; %s int s = 0; };\n}\n'%('friend class Q;' if second=='stays' else '')
    q=Q if second else ''
    main='#include "op.h"\n#include <cstdio>\nint main() {\n  legacy::P p;\n  int r = legacy::K::read(p) + p.get() + legacy::Traits<legacy::P>::n()%s;\n  std::printf("%%d\\n", r);\n  return r;\n}\n'%(' + legacy::Q().get()' if second else '')
    return {'dep/dep.h':dep,'own/op.h':OP%dict(before=q if where=='before' else '',after=q if where=='after' else '',k=k),'own/main.cpp':main}
def build(root,std):
    o=[]
    for cc in ('clang++-19','g++-13'):
        x=root/('x'+cc); c=subprocess.run([cc,f'-std=c++{std}','-I.','own/main.cpp','-o',str(x)],cwd=root,capture_output=True,text=True)
        o.append(str(subprocess.run([str(x)],capture_output=True).returncode) if c.returncode==0 else 'ERR '+c.stderr.splitlines()[0][:150])
    return '/'.join(o)
def case(name,files,env,flags=()):
    g={}
    for s in (17,20,23):
        r=W/'out'/re.sub(r'\W+','_',f'{name}_{s}'); shutil.rmtree(r,ignore_errors=True); p=r/'pre'
        for k,t in files.items(): (p/k).parent.mkdir(parents=True,exist_ok=True); (p/k).write_text(t)
        db=r/'cdb.json'; db.write_text(json.dumps([{'directory':str(p),'file':'own/main.cpp','command':f'/usr/bin/clang++-19 -std=c++{s} -I. -c own/main.cpp'}]))
        e=dict(os.environ,SLIP_HARNESS='1',**env)
        c=subprocess.run([SLIP,'migrate','run','--closed-world','--db',db,'--from','legacy','--to','acme','--owned',p/'own','--readonly',p/'dep','--store',r/'st','-j','2','--patch',r/'p','--summary',r/'q','--relative-to',p,'--judged-control','--judge-rounds','8','--placement-assumptions',*flags],capture_output=True,text=True,env=e)
        (r/'err').write_text(c.stderr)
        q=json.loads((r/'q').read_text()) if (r/'q').exists() else {}; sc=q.get('stayer_census',{})
        st={}
        for f in sorted((r/'st').glob('stay-explain.*')):
            for l in f.read_text().splitlines():
                l=l.split('\t')
                if len(l)>2 and l[0]!='-': st[l[2]]=l[0]
        shutil.copytree(p,r/'post'); psz=(r/'p').stat().st_size if (r/'p').exists() else 0
        ap=subprocess.run(['patch','-p0','-s','-i',str(r/'p')],cwd=r/'post',capture_output=True,text=True).returncode if psz else '-'
        txt=(r/'post/own/op.h').read_text(); lines=[l.strip() for l in txt.splitlines() if 'friend class' in l]
        key=(c.returncode,q.get('stop_reason'),'movers',sc.get('movers'),'stay',str(sorted(st.items())),'pre',build(p,s),'post',build(r/'post',s) if psz else '-','patch',psz>0 and ap,str(lines) if psz else '', '' if q else c.stderr[-300:], str([l[:200] for l in c.stderr.splitlines() if 'uncovered' in l][:1]))
        g.setdefault(key,[]).append(s)
    for k,s in g.items(): print('==',name,s,*[re.sub(r'legacy::','',str(x)) for x in k if x not in ('pre','post','patch')],sep=' | ')
M=[('tool as it is',{}, 'K'),('G has an edge',{'SLIP_T_GTIE':'1'}, 'K'),('K written in full',{},'legacy::K'),('G has an edge, K written in full',{'SLIP_T_GTIE':'1'},'legacy::K')]
if __name__=='__main__':
  for sec,wh in ((None,''),('moves','before'),('stays','before'),('moves','after'),('stays','after')):
    for n,e,k in M:
        nm=f'second class {sec} {wh}, {n}'
        if only in nm: case(nm,prog(sec,k,wh),dict(e,SLIP_TA_STAY_FIRST='1'))
