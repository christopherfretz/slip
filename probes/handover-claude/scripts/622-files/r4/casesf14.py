exec(open('$BUILD/622-scratch/r4/casesf10.py').read())
Z={}
for k in('const','body'):
    kw='constexpr' if k=='const' else 'inline'
    m=CASES[k+'-dest']['files']['m.cpp']
    Z[k+'-global-only']=dict(files={'dep/d.h':'#pragma once\nextern "C" %s int w(int);\n'%kw,'m.cpp':m})
    Z[k+'-dest-only']=dict(files={'dep/d.h':'#pragma once\nnamespace acme { extern "C" %s int w(int); }\n'%kw,'m.cpp':m})
CASES=Z
