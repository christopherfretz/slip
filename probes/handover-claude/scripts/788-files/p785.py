exec(open('$BUILD/788-scratch/progs.py').read())
for k in list(S):
    if k!='first': S.pop(k)
def infn(p):
    q=dict(p); q['own/a.cpp']=q['own/a.cpp'].replace('using namespace legacy;\n','').replace('static int f(int k) {\n','static int f(int k) {\n  using namespace legacy;\n'); return q
S['infn']=infn(S['first'])
S['infn_deptok']=infn({**S['first'],'dep/d.h':DEP+'namespace acme { namespace tok { enum Dep { other }; } }\n'})
S['infn_tokdir']=infn({**S['first'],'own/a.cpp':S['first']['own/a.cpp'].replace('tok::kw_##','kw_##').replace('using namespace legacy;','using namespace legacy;')})
S['infn_tokdir']['own/a.cpp']=S['infn_tokdir']['own/a.cpp'].replace('  using namespace legacy;','  using namespace legacy::tok;')
S['infn_tokdir_dep']={**S['infn_tokdir'],'dep/d.h':DEP+'namespace acme { namespace tok { enum Dep { other }; } }\n'}
S['first_deptok']={**S['first'],'dep/d.h':DEP+'namespace acme { namespace tok { enum Dep { other }; } }\n'}
