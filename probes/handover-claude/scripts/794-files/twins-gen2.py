import subprocess as sp,os,gen
KD='''#pragma once
struct X { explicit constexpr X() {} };
struct Y { };
struct B { };
constexpr int k(Y, const B &) { return 7; }
namespace legacy { }
namespace acme { constexpr int k(X, const B &) { return 9; } }
'''
T_='constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };\n'
def unit(ask,pre=''):
    u=gen.HD+'#include <concepts>\n#include <type_traits>\n#include "dep/dep.h"\n'+T_+pre+'\nnamespace legacy {\n'+gen.C0.replace('struct Arg00 {','struct Arg00 : ::B {')+'\ninline std::ostream &operator<<(std::ostream &o, const Arg00 &a) { return o << "v" << a.v; }\nbool right00() { Arg00 a, b; a.v = 1; b.v = 2; return '+gen.CP%'v1'+' && '+ask+'; }\n}\n'
    return u
T={'inv':(KD,unit('std::is_invocable_v<decltype((t)), const Arg00 &>')),
'invc':(KD,unit('std::invocable<decltype((t)), const Arg00 &>')),
'rng':(KD,unit('std::ranges::any_of(&a, &a + 1, t) == false').replace('return 0; };','return 0; };',1)),
'res':(KD,unit('sizeof(std::invoke_result_t<decltype((t)), const Arg00 &>) == 1')),
}
if __name__=='__main__':
  for n,(d,u) in T.items():
    r=[]
    for ns in('src','img'):
        os.makedirs(f'{n}/{ns}/dep',exist_ok=True)
        f=(lambda s:s.replace('legacy','acme')) if ns=='img' else (lambda s:s)
        open(f'{n}/{ns}/dep/dep.h','w').write(d); open(f'{n}/{ns}/u00.cpp','w').write(f(u)); open(f'{n}/{ns}/m.cpp','w').write(f(gen.MAIN))
        for std in('c++20','c++23'):
          for cc in('clang++-19','g++-13','g++-14'):
            x=sp.run([cc,'-std='+std,'-w',f'{n}/{ns}/u00.cpp',f'{n}/{ns}/m.cpp','-o','p2'],capture_output=True,text=True)
            r.append('X '+[l for l in x.stderr.split('\n') if 'error' in l][0][-90:] if x.returncode else sp.run(['./p2'],capture_output=True).returncode)
    print(n,r)
