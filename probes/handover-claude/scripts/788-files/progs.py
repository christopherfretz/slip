HN='''#pragma once
namespace legacy { namespace tok { enum Kind { unknown, kw_alpha, kw_ }; } inline int stayer() { return 1; } }
'''
RES='namespace acme { struct Resident { int r; }; }\n'
DEP='#pragma once\nnamespace acme { struct Dense { int d; }; inline int size(Dense x) { return x.d; } inline int stayer() { return 2; } }\n'
def P(define,cases,main='f(1) + 2 * f(2)',h=HN+RES,dep=DEP,pre='',post='',more=None,extra=''):
    d={'dep/d.h':dep,'own/a.h':h,'own/a.cpp':'#include "dep/d.h"\n#include "own/a.h"\n'+pre+'using namespace legacy;\n'+define+'static int f(int k) {\n  switch (k) {\n'+''.join('  %s\n'%c for c in cases)+'  default: return 0;\n  }\n}\n'+post+'int main() { return '+main+'; }\n'}
    d.update(more or {}); return d
C='#define CASE(NAME, V) case tok::kw_##NAME: return V;\n'
S['first']=P(C,['CASE(alpha, 3)','CASE(, 9)'])
S['nocollide']=P(C,['CASE(alpha, 3)','CASE(, 9)'],dep=DEP.replace('stayer','other'))
S['named_only']=P(C,['CASE(alpha, 3)'])
S['empty_only']=P(C,['CASE(, 9)'])
S['last']=P('#define CASE(V, NAME) case tok::kw_##NAME: return V;\n',['CASE(3, alpha)','CASE(9, )'])
S['middle']=P('#define CASE(A, NAME, B) case tok::kw_##NAME: return A + B;\n',['CASE(1, alpha, 2)','CASE(4, , 5)'])
S['comment']=P(C,['CASE(alpha, 3)','CASE(/*Empty*/, 9)'])
S['two']=P('#define CASE(N, M, V) case tok::kw_##N##M: return V;\n',['CASE(al, pha, 3)','CASE(, , 9)'])
S['two_one']=P('#define CASE(N, M, V) case tok::kw_##N##M: return V;\n',['CASE(alpha, , 3)','CASE(, , 9)'])
S['before']=P('#define CASE(N, V) case tok::N##kw_: return V;\n',['CASE(x, 3)','CASE(, 9)'],h=HN.replace('kw_alpha','xkw_')+RES)
S['string']=P('#define CASE(N, V) case tok::kw_##N: return V + int(sizeof(#N));\n',['CASE(alpha, 3)','CASE(, 9)'],'f(1) + f(2)')
S['nested']=P(C+'#define OUTER(N, V) CASE(N, V)\n',['OUTER(alpha, 3)','OUTER(, 9)'])
S['nested_both']=P(C+'#define OUTER(N, V) CASE(N, V)\n',['CASE(alpha, 3)','OUTER(, 9)'])
S['va_paste']=P('#define CASE(V, ...) case tok::kw_##__VA_ARGS__: return V;\n',['CASE(3, alpha)','CASE(9, )'])
S['va_gnu']=P('inline int sum(int a, int b = 0) { return a + b; }\n#define CASE(N, V, ...) case tok::kw_##N: return sum(V, ##__VA_ARGS__);\n',['CASE(alpha, 1, 2)','CASE(, 9)'])
S['va_opt']=P('inline int sum(int a, int b = 0) { return a + b; }\n#define CASE(N, V, ...) case tok::kw_##N: return sum(V __VA_OPT__(,) __VA_ARGS__);\n',['CASE(alpha, 1, 2)','CASE(, 9)'])
S['own_header']=P('#include "own/m.h"\n',['CASE(alpha, 3)','CASE(, 9)'],more={'own/m.h':'#pragma once\n'+C})
S['ro_header']=P('#include "dep/m.h"\n',['CASE(alpha, 3)','CASE(, 9)'],more={'dep/m.h':'#pragma once\n'+C})
XD='X(alpha, 3)\nX(, 9)\n#undef X\n'
S['xmacro']=P('#define X(N, V) + int(tok::kw_##N) * V\nstatic const int total = 0\n#include "own/x.def"\n;\n',['#define X(N, V) case tok::kw_##N: return V;','#include "own/x.def"'],'f(1) + 2 * f(2) + total',more={'own/x.def':XD})
# wrong twins: value or meaning changes if the macro body is respelled for all expansions
O='namespace other { namespace tok { enum Kind { unknown, kw_alpha = 5, kw_ = 6 }; }\nstatic int g(int k) {\n  switch (k) {\n%s  default: return 1;\n  }\n}\n}\n'
S['tw_other_empty']=P(C,['CASE(alpha, 3)'],'f(1) + 2 * other::g(6)',post=O%'  CASE(, 9)\n')
S['tw_other_named']=P(C,['CASE(, 9)'],'f(2) + 2 * other::g(5)',post=O%'  CASE(alpha, 3)\n')
S['tw_other_both']=P(C,['CASE(alpha, 3)','CASE(, 9)'],'f(1) + 2 * other::g(6)',post=O%'  CASE(, 9)\n')
# a tok of the destination beside the moved one, reached by one expansion
S['tw_dest_tok']=P(C,['CASE(alpha, 3)','CASE(, 9)'],dep=DEP+'namespace acme { namespace tok { enum Dep { kw_ = 7 }; } }\n')
S['tw_dest_tok_other']=P(C,['CASE(alpha, 3)','CASE(, 9)'],dep=DEP+'namespace acme { namespace tok { enum Dep { kw_beta = 7 }; } }\n')
S['tw_dest_use']=P(C,['CASE(alpha, 3)'],'f(1) + 2 * acme::g(7)',dep=DEP+'namespace acme { namespace tok { enum Dep { kw_ = 7 }; } }\n',h=HN.replace(', kw_ }',' }')+RES,post='namespace acme { static int g(int k) { switch (k) { CASE(, 9) default: return 1; } } }\n')
S['tw_dest_use_rev']=P(C,['CASE(, 9)'],'f(1) + 2 * acme::g(7)',dep=DEP+'namespace acme { namespace tok { enum Dep { kw_alpha = 7 }; } }\n',h=HN.replace('kw_alpha, ','')+RES,post='namespace acme { static int g(int k) { switch (k) { CASE(alpha, 3) default: return 1; } } }\n')
# two readers of one owned header, whose tok:: differs by reader
H2='#pragma once\n#ifdef SECOND\nnamespace alt { namespace tok { enum Kind { unknown = 3, kw_alpha, kw_ }; } }\nusing namespace alt;\n#else\nusing namespace legacy;\n#endif\n'
M2='#include "own/m.inc"\n'
INC='#define CASE(NAME, V) case tok::kw_##NAME: return V;\n'
S['tw_two_readers']={'dep/d.h':DEP,'own/a.h':HN+RES,'own/m.inc':INC,
 'own/a.cpp':'#include "dep/d.h"\n#include "own/a.h"\n#include "own/m.inc"\nusing namespace legacy;\nint g(int);\nstatic int f(int k) { switch (k) { CASE(alpha, 3) CASE(, 9) default: return 0; } }\nint main() { return f(2) + 2 * g(5); }\n',
 'own/b.cpp':'#include "dep/d.h"\n#include "own/m.inc"\nnamespace alt { namespace tok { enum Kind { unknown = 3, kw_alpha, kw_ }; } }\nusing namespace alt;\nint g(int k) { switch (k) { CASE(, 4) default: return 0; } }\n'}
# two readers of one owned macro, one with named calls only, one with empty calls only
S['readers_split']={'dep/d.h':DEP,'own/a.h':HN+RES,'own/m.inc':INC,
 'own/a.cpp':'#include "dep/d.h"\n#include "own/a.h"\n#include "own/m.inc"\nusing namespace legacy;\nint g(int);\nstatic int f(int k) { switch (k) { CASE(alpha, 3) default: return 0; } }\nint main() { return f(1) + 2 * g(2); }\n',
 'own/b.cpp':'#include "dep/d.h"\n#include "own/a.h"\n#include "own/m.inc"\nusing namespace legacy;\nint g(int k) { switch (k) { CASE(, 9) default: return 0; } }\n'}
S['two_pasted']=P('#define CASE(N, M, V) case tok::kw_##N##M: return V;\n',['CASE(al, pha, 3)','CASE(alpha, , 9)'],'f(1)',h=HN.replace('kw_ }','kw_beta }')+RES).copy()
S['two_pasted']['own/a.cpp']=S['two_pasted']['own/a.cpp'].replace('CASE(alpha, , 9)','CASE(beta, , 9)').replace('f(1)','f(1) + 2 * f(2)')
S['arg_survivor']=P('#define CASE(N, M, V) case tok::N##M: return V;\n',['CASE(kw_al, pha, 3)','CASE(kw_, , 9)'])
S['arg_survivor_2']=P('#define CASE(N, M, V) case tok::N##M: return V;\n',['CASE(kw_al, pha, 3)','CASE(, kw_, 9)'])
S['plain_last']=P('#define CASE(N, V) case tok::N##kw_: return V;\n',['CASE(, 9)'])
