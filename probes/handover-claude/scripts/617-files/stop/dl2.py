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
P={'new-dtor':base('newdtor','int u1() { struct L { M m; Z z; L() = default; ~L() = default; }; L *l = new L; return l->m.v; }','u1()'),
'new-dtor-right':base('newright','int u1() { struct L { Z z; L() = default; ~L() = default; }; L *l = new L; return l->z.k + 7; }','u1()')}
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
