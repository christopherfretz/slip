S={}
exec(open('$BUILD/788-scratch/progs.py').read()); BASE=S['first']; S={}
def X(n,macros,calls,score='f(tok::kw_alpha) + 2 * f(tok::kw_)'):
    S[n]={'dep/d.h':'#pragma once\nnamespace acme { struct Dense { int d; };\ninline int size(Dense x) { return x.d; } inline int stayer() { return 2; } }\n',
     'own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy { namespace tok { enum Kind { unknown, kw_alpha, kw_beta, kw_ }; }\nnamespace tik { enum Kind { none, kw_alpha }; }\ninline int stayer() { return 1; } }\nnamespace acme { struct Resident { int r; }; }\n',
     'own/a.cpp':'#include "own/a.h"\nusing namespace legacy;\ninline int sum(int a, int b = 0) { return a + b; }\n'+macros+'static int f(int k) { switch (k) { '+calls+' default: return 0; } }\nint main() { return '+score+'; }\n'}
R='return V;\n'
X('va_opt_pasted','#define CASE(V, ...) case tok::kw_ ## __VA_OPT__(alpha): '+R,'CASE(3, 1) CASE(9)')
X('comma_paste','#define CASE(N, V, ...) case tok::kw_##N: return sum(V, ##__VA_ARGS__);\n','CASE(alpha, 1, 2) CASE(, 9)')
X('arg_left','#define CASE(N, M, V) case tok::N##M: '+R,'CASE(kw_al, pha, 3) CASE(kw_, , 9)')
X('empty_before','#define CASE(N, V) case tok::N##kw_: '+R,'CASE(, 9)','f(tok::kw_)')
X('run_of_two','#define CASE(N, V) case tok::kw_ ## ## N: '+R,'CASE(alpha, 3) CASE(, 9)')
X('run_empty_only','#define CASE(N, V) case tok::kw_ ## ## N: '+R,'CASE(, 9)','f(tok::kw_)')
X('head_empty','#define CASE(P, N, V) case P tok::kw_ ## N: '+R,'CASE(, alpha, 3) CASE(, , 9)')
X('chain_other','#define CASE(N, V) case tok::kw_ ## N: return V + 0 ## N ## 0;\n','CASE(, 9)','f(tok::kw_)')
X('two_heads','#define CASE(N, V) case tok::kw_ ## N + 0 * tik::kw_alpha ## N: '+R,'CASE(, 9)','f(tok::kw_)')
X('type_head','#define DEF(N) static tok::Kind v##N = tok::kw_ ## N;\nDEF(alpha) DEF()\n','case 1: return v == v1a;','int(v) + 20 * int(valpha)')
S['type_head']['own/a.cpp']=S['type_head']['own/a.cpp'].replace('case 1: return v == v1a;','')
X('empty_all','#define CASE(N, M, V) case tok::kw_ ## N ## M: '+R,'CASE(, , 9)','f(tok::kw_)')
X('stringized','#define CASE(N, V) case tok::kw_ ## N: return V + sizeof("" #N) - sizeof("" #N);\n','CASE(alpha, 3) CASE(, 9)')
