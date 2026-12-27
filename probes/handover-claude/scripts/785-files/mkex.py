import os,shutil
S='$BUILD/785-scratch/ex'; shutil.rmtree(S,ignore_errors=True)
D='#pragma once\nnamespace acme { struct Dep { int v; }; inline int d() { return 0; } }\n'
P='#include "dep/d.h"\nnamespace %s { inline int f() { return 7; } }\nnamespace other { inline int f() { return 50; } }\n%s\n'
def w(n,pre,post):
    for s,a,t in(('pre','legacy',pre),('post','acme',post)):
        os.makedirs(f'{S}/{n}/{s}/dep'); open(f'{S}/{n}/{s}/dep/d.h','w').write(D); open(f'{S}/{n}/{s}/m.cpp','w').write(P%(a,t))
G='int g() { using namespace %s; return f(); }\n'; H='int h() { using namespace %s; return f(); }\n'; M='int main() { return %s; }'
w('changed',G%'legacy'+M%'g()',G%'other'+M%'g()')
w('right',G%'legacy'+M%'g()',G%'acme'+M%'g()')
w('added',G%'legacy'+M%'g()',G%'acme'+H%'other'+M%'g()')
w('removed',G%'legacy'+H%'legacy'+M%'g()',G%'acme'+M%'g()')
w('swapped',G%'legacy'+M%'g()',H%'other'+M%'h()')
