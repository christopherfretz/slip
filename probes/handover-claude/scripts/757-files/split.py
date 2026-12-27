# split.py <tag=bin[+x],..> [modes] [stds]: `has` stays and writes detail::Info<X> in its return type; `kas` moves and writes the same type; b.cpp instantiates kas explicitly
import sys,os,re,subprocess
import run as Rn
DEP='#pragma once\n#include <type_traits>\nnamespace legacy { struct Thing { int n = 1; }; }\n#define THING() Thing\n'
I='#pragma once\n#include "dep.h"\n%snamespace legacy { namespace md {\nnamespace detail { template <class V> struct Info { static const int value = 4; }; }\ninline int apart() { return 8; }\n} }\n'
HAS='#pragma once\n#include "i.h"\nnamespace legacy { namespace md {\ntemplate <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> has(int m) { return %s + m; }\n} }\n'
KAS='#pragma once\n#include "i.h"\nnamespace legacy { namespace md {\ntemplate <class X> std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m);\nextern template std::enable_if_t<detail::Info<int>::value == 4, int> kas<int>(int);\n} }\n'
B='#include "k.h"\nnamespace legacy { namespace md {\ntemplate <class X> std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m) { return 100 + m; }\ntemplate std::enable_if_t<detail::Info<int>::value == 4, int> kas<int>(int);\n} }\n'
M='#include "has.h"\n#include "k.h"\nint main() { return legacy::md::has<int>(3) + legacy::md::kas<int>(2) + legacy::md::apart(); }\n'
P={
 # the read-only macro holds `has`; a macro used in md's text makes the image lookup fail
 'macro':({'i.h':I%'','has.h':HAS%'THING()().n','k.h':KAS,'b.cpp':B,'m.cpp':M},{'dep.h':DEP},''),
 # no macro at all: `has` held by policy, the lookup answers
 'plain':({'i.h':I%'','has.h':HAS%'1','k.h':KAS,'b.cpp':B,'m.cpp':M},{'dep.h':DEP},'stay legacy::md::has\n'),
}
if __name__=='__main__':
    ms=sys.argv[2].split(',') if len(sys.argv)>2 else ['engine']; st=tuple(sys.argv[3].split(',')) if len(sys.argv)>3 else ('c++20',)
    for k,(s,d,pol) in P.items():
        for tb in sys.argv[1].split(','):
            t,b=tb.split('='); x=t.split('+'); Rn.env['X757']=x[1] if len(x)>1 else ''; Rn.BIN=b
            Rn.run('S-%s-%s'%(t.replace('+','_'),k),s,d,policy=pol,stds=st,modes=ms,show=())
            for sd in st:
                for m in ms:
                    D=f'{Rn.S}seeds/S-{t.replace("+","_")}-{k}/{sd}-{m}'
                    p=open(D+'/final.patch').read() if os.path.exists(D+'/final.patch') else ''
                    print('    writes:',sorted(set(re.findall(r'^\+.*?(\S*detail::Info<\w+>)',p,re.M))))
