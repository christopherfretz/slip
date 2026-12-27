import os,subprocess,sys
CL=lambda init:f"""inline int n=0; inline int next(){{return ++n;}}
template<class T> struct X{{ static const int m; }};
template<class T> const int X<T>::m={init};
template<class T> auto af(){{ return X<T>::m; }}
template<class T> struct C{{ decltype(af<T>()) k; }};
struct B{{}}; template<class U,class V> int hit(const U&,const V&){{return 0;}}
namespace legacy{{ }} namespace acme{{ int hit(const B&,C<int>); }}
"""
OWN={'h.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy{ struct E:B{}; }\n','m.cpp':'''#include "h.h"
using namespace legacy;
void u0(E); void u1(E); void u2(E); void u3(E); void u4(E); void u5(E);
void u6(E); void u7(E); void u8(E); void u9(E); void u10(E); void u11(E);
void u12(E); void u13(E); void u14(E); void u15(E); void u16(E); void u17(E);
void u18(E); void u19(E); void u20(E); void u21(E); void u22(E); void u23(E);
int x=hit(E{},0);
int a=next();
int q=X<long>::m;
int z=sizeof(C<int>);
int main(){ return a*16+X<int>::m*4+X<long>::m; }
'''}
SEC='''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
'''
TAIL='''struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
'''
P={'own-wrong':{'dep/d.h':CL('next()').replace('namespace legacy{ } ',''),**OWN},'own-right':{'dep/d.h':CL('3').replace('namespace legacy{ } ',''),**OWN},
'section':{'dep/d.h':SEC+'''template <class T> struct St { __attribute__((section("regset"), used)) static int v; };
template <class T> int St<T>::v = sizeof(T) == 4 ? 7 : 50;
extern int __start_regset[];
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
'''+TAIL,'m.cpp':'''#include "dep/d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return __start_regset[0]; }
'''},
'asm':{'dep/d.h':SEC+'''inline int n = 7;
template <class T> void reg() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> void put() { __asm__(".pushsection .init_array,\\"aw\\"\\n.quad %c0\\n.popsection" :: "i"(&reg<T>)); }
template <class T> auto touch() { return &put<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
'''+TAIL,'m.cpp':'''#include "dep/d.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
void (*pa)() = &put<int>; void (*pb)() = &put<long>; int zz = sizeof(K<int>);
int main() { return n; }
'''}}
R='$NOTES/674-files/rejected-candidate/before.cpp'
P['reject']={'m.cpp':open(R).read()}
P['reject-noz']={'m.cpp':open(R).read().replace('int z = sizeof(K<int>);\n','')}
for k in 'wrong','right':
    o=P['own-'+k]
    P['nested-'+k]={**o,'k.h':o['h.h'],'h.h':'#pragma once\n#include "k.h"\nnamespace legacy{ struct F; }\n'}
    P['computed-'+k]={**o,'m.cpp':o['m.cpp'].replace('#include "h.h"\n','#define H "h.h"\n#include H\n')}
only=sys.argv[1:]
for name,files in P.items():
    if only and name not in only: continue
    for side in 'pre','post':
        for f,t in files.items():
            if side=='post' and not f.startswith('dep/'):
                t=t.replace('namespace legacy','namespace acme').replace('legacy::','acme::')
            p=f'{name}/{side}/{f}'; os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
    for std in 'c++17','c++20','c++23':
        row=[]
        for cc in 'clang++-19','g++-13','g++-14':
            for o in '-O0','-O2':
                v=[]
                for side in 'pre','post':
                    e=f'{name}/{side}/a.out'
                    if os.path.exists(e): os.remove(e)
                    c=subprocess.run([cc,'-std='+std,o,'-w',f'{name}/{side}/m.cpp','-o',e],capture_output=True,text=True)
                    v.append(str(subprocess.run([e]).returncode) if c.returncode==0 else 'E:'+[l for l in c.stderr.splitlines() if 'error' in l or 'undefined' in l][0][-50:])
                row.append(f"{cc[:-3] if 'clang' in cc else cc}{o} {'->'.join(v)}")
        print(name,std,' | '.join(row))
