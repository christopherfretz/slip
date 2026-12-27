import subprocess,json,pathlib,shutil,os
BIN={'main':'$BUILD/target/main-01ba21a98e/release/slip'}
if os.environ.get('B2'): BIN['609']=os.environ['B2']
E='#pragma once\ntemplate<bool, class T = void> struct enable_if {};\ntemplate<class T> struct enable_if<true, T> { using type = T; };\n'
bS=E+'''struct Stream { int v; };
template<class T> auto printable(const T &t) { return t; }
namespace old { template<class O, class T> typename enable_if<sizeof(T) == 0, O&&>::type operator<<(O &&o, const T &) { o.v = 50; return static_cast<O&&>(o); } }
'''
bM='''#include "dep/stay.h"
namespace old { struct X {}; }
struct Printer {
  template<class T> static auto PrintValue(const T &v, Stream *os) -> decltype((void)(*os << printable(v))) { *os << v; }
  static void PrintValue(...) {}
};
int main() { Stream o{7}; Printer::PrintValue(old::X{}, &o); return o.v; }
'''
eS=E+'''namespace old {
template<class E, class = void> struct enabled { static constexpr bool value = false; };
template<class E> struct enabled<E, typename enable_if<(sizeof(E::LARGEST) >= 0)>::type> { static constexpr bool value = true; };
namespace Detail { template<class E, class = typename enable_if<enabled<E>::value>::type> E operator|(E l, E r) { return E((int(l) | int(r)) + 40); } }
using Detail::operator|;
}
'''
eM='''#include "dep/stay.h"
namespace old { struct S { enum Flags { A = 1, B = 6 }; int m() const { unsigned Mask = A | B; return int(Mask); } }; }
int main() { return old::S().m(); }
'''
edM=eM.replace('int m() const { unsigned Mask = A | B; return int(Mask); }','int m(int i = A | B) const { return i; }')
fS='''#pragma once
template<class T> T &&declval();
struct Stream { int operator<<(long) { return 7; } };
int pick(...);
template<class T> typename T::bad pick(const T&);
template<class T> auto check(const T& x) { return pick(x); }
namespace old { template<class T> typename decltype(check(declval<T>()))::missing operator<<(Stream &, const T&) { return 50; } }
'''
fM='''#include "dep/stay.h"
namespace old { struct X { operator long() const { return 1; } }; }
int use(Stream &s, old::X x) { return s << x; }
int main() { Stream s; return use(s, old::X()); }
'''
# holder with one type more: StreamSwitch like gtest, YAMLIOTest's attempt row
gS=E+'''struct Stream { int v; };
namespace old { template<class O, class T> typename enable_if<sizeof(T) == 0, O&&>::type operator<<(O &&o, const T &) { o.v = 50; return static_cast<O&&>(o); } }
template<class T> const T &dv();
template<class T, class = void> struct Switch { static int get(const T &) { return 7; } };
template<class T> struct Switch<T, decltype((void)(*(Stream *)nullptr << dv<T>()))> { static int get(const T &) { return 50; } };
'''
gM='''#include "dep/stay.h"
namespace old { struct X {}; }
int main() { return Switch<old::X>::get(old::X()); }
'''
P={'B':(bS,bM),'B wrong':(bS.replace('== 0','!= 0'),bM),'E':(eS,eM),'E wrong':(eS,eM.replace('Flags {','Flags { LARGEST = 4,')),'E-default':(eS,edM),'E-default wrong':(eS,edM.replace('Flags {','Flags { LARGEST = 4,')),
'F':(fS,fM),'F wrong':(fS.replace('typename decltype','decltype').replace('::missing',''),fM),'G switch':(gS,gM),'G switch wrong':(gS.replace('== 0','!= 0'),gM)}
CC=[['clang++-19'],['g++-13'],['g++-14']]
def val(q,c,s):
    r=subprocess.run([*c,'-w','-std=c++'+s,'-I.','m.cpp','-o','x'],cwd=q,capture_output=True,text=True)
    return 'nb' if r.returncode else str(subprocess.run(['./x'],cwd=q).returncode)
for n,(h,m) in P.items():
  for s in ('17','23'):
    for bn,S in BIN.items():
     for mn,mf in (('engine',['--judged-control','--judge-rounds','40']),('ladders',['--site-ladders','--judge-rounds','20'])):
        w=pathlib.Path('$BUILD/scratch/w494/w'); shutil.rmtree(w,ignore_errors=True); q=w/'own'; (q/'dep').mkdir(parents=True); (w/'pol').write_text('')
        (q/'dep/stay.h').write_text(h); (q/'m.cpp').write_text(m); a=[val(q,c,s) for c in CC]
        (w/'cdb.json').write_text(json.dumps([dict(directory=str(q),file='m.cpp',arguments=['clang++-19','-std=c++'+s,'-I'+str(q),'-c','m.cpp'])]))
        env={**os.environ,'SLIP_HARNESS':'1'}; R=lambda *x: subprocess.run([S,*x],cwd=w,capture_output=True,text=True,env=env)
        r=R('migrate','run','--closed-world','--from','old','--to','acme','-j','2',*mf,'--db','cdb.json','--owned','own','--readonly','own/dep','--store','st','--policy','pol','--patch','p','--summary','q','--declared','decl','--relative-to',str(w))
        try: d=json.loads((w/'q').read_text())
        except Exception: print(n,s,bn,mn,'NO SUMMARY',r.stderr[-200:]); continue
        pt=(w/'p').read_text() if (w/'p').exists() else ''
        if pt.strip():
            moved=[l for l in pt.splitlines() if l.startswith('+') and 'acme' in l]
            subprocess.run(['patch','-p0','-s','-i','p'],cwd=w); b=[val(q,c,s) for c in CC]
            print(f"{'*** ' if a!=b else ''}{n} | {s} {bn} {mn} | {'/'.join(a)} -> {'/'.join(b)} | {moved[0][:90] if moved else pt[:80]}",flush=True)
        else: print(f"{n} | {s} {bn} {mn} | {'/'.join(a)} | nothing {d['stop_reason']}",flush=True)
