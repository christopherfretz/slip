"""dl.py <slip>: wrong programs whose only evidence is a cause of the 22: deferred exception specs (through migrate run), linker requests (hand pair)."""
import sys,json,pathlib,shutil,re,subprocess
sys.argv=[sys.argv[0],sys.argv[1],sys.argv[1]]
sys.path.insert(0,'$BUILD/617-scratch'); import fx4 as F, ord2 as o
S=sys.argv[1]; W=pathlib.Path('$BUILD/617-scratch/dl')
D={'llvm::msys':'','x':''}
def base(n,local,main):
    return f'''namespace llvm::msys {{ namespace {n} {{ struct E {{ }}; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); }} }}
struct Z {{ int k = 0; ~Z() {{ }} }};
struct M {{ int v; template<class U = llvm::msys::{n}::E, class V = decltype(f(U{{}}, 0))> M() : v(7) {{ }} template<class... A> M(A...) : v(50) {{ }} M(const M&) = default; }};
inline int u0() {{ M m; return m.v; }}
namespace llvm::msys {{ namespace {n} {{ template<class T> char f(const T&, int); }} }}
inline int u4() {{ M m; return m.v; }}
namespace llvm::sys {{ namespace {n} {{ char f(msys::{n}::E&&, long); inline int other() {{ return 1; }} }} }}
{local}
int main() {{ return {main}; }}
'''
P={'dtor':base('dtor','int u1() { struct L { M m; Z z; L() = default; ~L() = default; }; L l; return l.m.v; }','u1()'),
'dtor-only-z':base('dtorz','int u1() { struct L { M m; Z z; L() = default; ~L() = default; }; L l; return 7; }','u1()'),
'in-template':base('intemplate','template<class T> int u1() { struct L { M m; T t; L() = default; }; L l; return l.m.v; }','u1<int>()'),
'plain':base('plain','int u1() { struct L { M m; L() = default; }; L l; return l.m.v; }','u1()')}
F.O=W
def go(n,std,m):
    w=W/f'{n}-new-{m[0]}{std[-2:]}'
    r=F.one(((n,std,{'m.cpp':P[n]}),('new',S),(m[0]+std[-2:],m[1])))
    v=lambda d:'/'.join((lambda q:'NB' if q.returncode else str(o.sh([w/'x'],w).returncode))(o.sh([c,'-std='+std,'-w',d/'m.cpp','-o',w/'x'],w)) for c in('clang++-19','g++-14'))
    out=v(w/'s'); p=w/'p'
    if p.exists() and p.read_text().strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p.read_text(),text=True); out+=' -> '+v(w/'i')
    h=w/'h'; h.mkdir(); (h/'m.cpp').write_text(P[n].replace('namespace llvm::sys','namespace llvm::msys').replace('msys::'+ '','msys::')); 
    j=json.loads((w/'j').read_text()); rj=[(z,y.get('reasons'),y.get('findings'),y.get('causes')) for x in j.get('rounds',[])[:1] for z in('rejected','published_not_verified') for y in (x.get('publication') or {}).get(z,[])]
    print(n,std,m[0],out,'hand',v(h),r,rj,flush=True)
if __name__=='__main__':
  W.mkdir(exist_ok=True)
  for n in P:
    for std in('c++17','c++20','c++23'):
      for m in(('ord',[]),('lad',['--site-ladders'])): go(n,std,m)
  # linker requests
  w=W/'lib'; shutil.rmtree(w,ignore_errors=True); (w/'pre').mkdir(parents=True); (w/'post').mkdir()
  for l,v in(('legacy',7),('acme',50)):
    (w/f'{l}.c').write_text(f'int v(void) {{ return {v}; }}\n'); o.sh(['clang-19','-c',f'{l}.c','-o',f'{l}.o'],w); o.sh(['ar','rcs',f'lib{l}.a',f'{l}.o'],w)
  t='#define NS legacy\n#define STR_(x) #x\n#define STR(x) STR_(x)\n#pragma comment(lib, STR(NS))\nextern "C" int v();\nnamespace NS { inline int f() { return v(); } }\nint main() { return legacy::f(); }\n'
  for d,x in(('pre',t),('post',t.replace('NS legacy','NS acme').replace('legacy::f','acme::f'))):
    (w/d/'m.cpp').write_text(x); q=o.sh(['clang++-19','-std=c++20','-fuse-ld=lld','-L.',f'{d}/m.cpp','-o','x'],w); print('lib',d,q.stderr[-200:] if q.returncode else o.sh([w/'x'],w).returncode)
  (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'pre'),'file':'m.cpp','arguments':['clang++','-std=c++20','-c','m.cpp']}])); (w/'rule').write_text('relocate legacy => ::acme\n')
  q=o.sh([S,'parse','-j','1','--db','cdb.json','--store','st','--owned','pre'],w); plan=next((l[5:].strip() for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
  a=o.sh([S,'declare','-j','1','--plan',plan,'--from','rule','--out','d','--store','st','--owned','pre','--root','pre','--post','post'],w)
  b=o.sh([S,'verify','-j','1','--findings','1000','--plan',plan,'--declared','d','--root','pre','--post','post','--store','st','--report','r.json'],w)
  print('lib verify',json.dumps(json.loads((w/'r.json').read_text())['findings'])[:900] if (w/'r.json').exists() else a.stderr+b.stderr)
