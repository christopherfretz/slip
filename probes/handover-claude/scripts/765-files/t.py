import subprocess,itertools
# (name, before, after): text by hand; no device in any
def prog(dest_late, use, src='struct A{}; ', mv=False, extra=''):
    ns = 'acme' if mv else 'legacy'
    early='namespace acme{}\n'
    lib='struct Any{template<class T> Any(const T&){}};\ninline int f(Any){return 7;}\n'
    return early+lib+f'namespace {ns}{{ {src} }}\n'+use.replace('NS',ns)+dest_late+extra
use='template<class T> int use(T t){return f(t);}\nint now(){return use(NS::A());}\n'
main='#include <cstdio>\nint main(){printf("%d\\n",now());}\n'
P={
 'function':(use,'namespace acme{ template<class T> int f(T){return 9;} }\n'),
 'inline_namespace':(use,'namespace acme{ inline namespace v{ template<class T> int f(T){return 9;} } }\n'),
}
rows=[]
for n,(u,l) in P.items():
    rows.append((n,prog(l,u)+main,prog(l,u,mv=True)+main))
    rows.append((n+' CONTROL late block first',l.replace('namespace acme{','namespace acme{',1)+prog('',u)+main,l+prog('',u,mv=True)+main))
b='''struct Any{template<class T> Any(const T&){}};
inline int f(Any){return 7;}
namespace dst{ struct B; }
namespace NS{ struct E; }
template<class T> int use(T*t){return f(t);}
int now(){return use((NS::E*)nullptr);}
namespace dst{ struct B{ }; template<class T> int f(T){return 9;} }
namespace NS{ struct E: dst::B{ }; }
'''
rows.append(('late completion, base elsewhere (no move: one image)',b.replace('NS','legacy')+main,b.replace('NS','acme')+main))
C=[('clang19','clang++-19'),('clang22','clang++-22'),('g++13','g++-13'),('g++14','g++-14')]
for n,a,z in rows:
    print(n)
    for std in ('c++17','c++20','c++23'):
        out=[]
        for cn,c in C:
            v=[]
            for t in (a,z):
                open('p.cpp','w').write(t)
                r=subprocess.run([c,'-std='+std,'-w','p.cpp','-o','p'],capture_output=True,text=True)
                v.append(subprocess.run(['./p'],capture_output=True,text=True).stdout.strip() if r.returncode==0 else 'CE '+r.stderr.split('\n')[0][:80])
            out.append(f'{cn} {v[0]}->{v[1]}')
        print('  ',std,' | '.join(out))
