exec(open('$BUILD/788-scratch/progs.py').read())
K={}
K['ro_named']=P('#include "dep/m.h"\n',['CASE(alpha, 3)'],more={'dep/m.h':'#pragma once\n'+C})
K['ro_plain']=P('#include "dep/m.h"\n',['CASE(kw_alpha, 3)'],more={'dep/m.h':'#pragma once\n#define CASE(NAME, V) case tok::NAME: return V;\n'})
K['arg_named']=P('#define CASE(N, M, V) case tok::N##M: return V;\n',['CASE(kw_al, pha, 3)'])
K['two_named']=P('#define CASE(N, M, V) case tok::kw_##N##M: return V;\n',['CASE(al, pha, 3)','CASE(be, ta, 9)'],'f(1) + 2 * f(2)',h=HN.replace('kw_ }','kw_beta }')+RES)
S=K
