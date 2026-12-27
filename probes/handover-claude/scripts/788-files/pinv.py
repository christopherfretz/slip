S={}
H='''#pragma once
#include "dep/d.h"
namespace legacy { namespace tok { enum Kind { unknown, kw_alpha, kw_beta, kw_ }; }
STAY}
'''
D='#pragma once\nnamespace acme { struct Dense { int d; };\ninline int size(Dense x) { return x.d; } inline int stayer() { return 2; } }\n'
def mk(n,calls,mac='#define TWO(N, M) f(tok::kw_ ## N ## , ## M)\n'):
    for st in ('stay','all'):
        S[f'{n}_{st}']={'dep/d.h':D,'own/a.h':H.replace('STAY','inline int stayer() { return 1; } ' if st=='stay' else ''),
         'own/a.cpp':'#include "own/a.h"\nusing namespace legacy;\n'+mac+'static int f(int k, int v) { return k * 10 + v; }\nint main() { return '+calls+'; }\n'}
mk('named','TWO(alpha, 3) + TWO(beta, 4)')
mk('both','TWO(alpha, 3) + 2 * TWO(, 4)')
mk('empty','TWO(, 4)')
mk('valid','TWO(alpha, 3) + TWO(beta, 4)','#define TWO(N, M) f(tok::kw_ ## N, M)\n')
mk('valid_both','TWO(alpha, 3) + 2 * TWO(, 4)','#define TWO(N, M) f(tok::kw_ ## N, M)\n')
