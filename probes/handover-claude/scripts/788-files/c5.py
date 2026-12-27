S={}
DEP='#pragma once\nnamespace acme { struct Dense { int d; }; inline int size(Dense x) { return x.d; } inline int stayer() { return 2; } }\n'
KIND='#pragma once\nnamespace legacy { namespace tok { enum Kind : unsigned short { unknown, kw_alpha, kw_ }; } }\n'
def P(diag,define='#define CASE(NAME, V) case tok::kw_##NAME: return V;\n',use='CASE(alpha, 3) CASE(beta, 9)',more=''):
    return {'dep/d.h':DEP,'own/kind.h':KIND.replace('kw_ }','kw_beta }'),'own/diag.h':'#pragma once\nnamespace legacy {\n'+diag+'}\n',
     'own/a.cpp':'#include "dep/d.h"\n#include "own/diag.h"\n#include "own/kind.h"\nnamespace legacy { inline int stayer() { return 1; } }\nnamespace acme { struct Resident { int r; }; }\nusing namespace legacy;\n'+define+'static int f(tok::Kind k) {\n  switch (k) {\n '+use+'\n  default: return 0;\n  }\n}\n'+more+'int main() { return f(tok::kw_alpha) + 2 * f(tok::kw_beta); }\n'}
OP='namespace tok { enum Kind : unsigned short; }\n'
S['opaque_alone']=P(OP)
S['opaque_fwd_defined']=P('struct Known;\n'+OP+'struct Known { int k; };\n')
S['opaque_fwd_undefined']=P('struct Never;\n'+OP)
S['opaque_fwd_undefined_used']=P('struct Never;\n'+OP+'struct Held { Never *n; tok::Kind k; };\n')
S['fwd_undefined_only']=P('struct Never;\nstruct Held { Never *n; };\n')
ST='struct Stay { int m() const; int u() const { return m(); } };\n'
S['stay_opaque']=P(ST+OP+'inline int size2(const Stay &s) { return s.u(); }\n')
S['stay_opaque_plain']=P(ST+OP,define='#define CASE(NAME, V) case NAME: return V;\n',use='CASE(tok::kw_alpha, 3) CASE(tok::kw_beta, 9)')
S['stay_only']=P(ST)
