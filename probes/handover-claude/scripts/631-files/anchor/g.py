import subprocess
P='#include <cstdio>\ninline int next(const char* n) { std::printf("%s ", n); static int i; return ++i; }\ntemplate <class T> struct X { static int m; };\ntemplate <class T> int X<T>::m = next("m");\n'
C={'reopened':'namespace N { inline int a = next("a"); }\ninline int b = next("b");\nnamespace N { static_assert(&X<int>::m != nullptr); }\ninline int c = next("c");\n',
'reopened-use':'namespace N { inline int a = next("a"); }\ninline int b = next("b");\nnamespace N { static_assert(&X<int>::m != nullptr); }\ninline int c = next("c");\nint* use = &X<int>::m;\n',
'nonstatic':'namespace N { int a = next("a"); }\nint b = next("b");\nnamespace N { static_assert(&X<int>::m != nullptr); }\nint c = next("c");\n',
'alias':'namespace N { inline int a = next("a"); }\ninline int b = next("b");\nnamespace N { template <int* P> struct T0 {}; using A = T0<&X<int>::m>; }\ninline int c = next("c");\n',
'control-object':'namespace N { inline int a = next("a"); }\ninline int b = next("b");\nnamespace N { inline int* u = &X<int>::m; }\ninline int c = next("c");\n',
'class-inst-def':'inline int a = next("a");\ntemplate struct X<int>;\ninline int c = next("c");\n',
'var-inst-def':'inline int a = next("a");\ntemplate int X<int>::m;\ninline int c = next("c");\n',
'nested-class':'inline int a = next("a");\nstruct O { static inline int p = next("p"); struct I { static inline int q = next("q") + 0 * X<int>::m; }; static inline int r = next("r"); };\ninline int c = next("c");\n'}
for n,t in C.items():
    for std in('17','20','23'):
        o=[]
        for cc in('clang++-19','g++-14'):
            open('x.cpp','w').write(P+t+'int main() { }\n'); q=subprocess.run([cc,'-std=c++'+std,'-w','x.cpp','-o','x'],capture_output=True,text=True)
            o.append(cc[:3]+': '+('REJ '+q.stderr[:150] if q.returncode else subprocess.run(['./x'],capture_output=True,text=True).stdout))
        print(f'{n:15}c++{std} ',' | '.join(o))
