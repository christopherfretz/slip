import subprocess
# (common, global f giving 7, other::f giving 50, call)
C={
'enum_char':('enum E : char { e };','constexpr int f(int){return 7;}','constexpr int f(char){return 50;}','f(e)'),
'enum_short_long':('enum E : unsigned char { e };','constexpr int f(int){return 7;}','constexpr int f(long){return 50;}','f(e)'),
'explicit_default':('struct X { explicit constexpr X(){} };','constexpr int f(int){return 7;}','constexpr int f(X){return 50;}','f({})'),
'explicit_default2':('struct X { explicit constexpr X(){} }; struct Y{};','constexpr int f(Y){return 7;}','constexpr int f(X){return 50;}','f({})'),
'bitfield':('struct B { long b:3; }; ','constexpr int f(int){return 7;}','constexpr int f(long){return 50;}','f(B{1}.b)'),
'ubitfield':('struct B { unsigned b:3; }; ','constexpr int f(int){return 7;}','constexpr int f(unsigned){return 50;}','f(B{1}.b)'),
'array':('','constexpr int f(const int(&)[]){return 7;}','constexpr int f(const int(&)[1]){return 50;}','f({1})'),
'noexceptptr':('constexpr void p() noexcept {}','constexpr int f(void(*)()){return 7;}','constexpr int f(void(*)() noexcept){return 50;}','f(&p)'),
'pack':('','template<class T> constexpr int f(T,int=0){return 7;}','template<class... T> constexpr int f(T...){return 50;}','f(1)'),
'pack2':('','template<class T,class...U> constexpr int f(T,U...){return 7;}','template<class T> constexpr int f(T,int=0){return 50;}','f(1)'),
'ttp':('template<class T,class U=int> struct A{};','template<template<class> class P,class T> constexpr int f(P<T>*){return 7;}','template<class T> constexpr int f(T*){return 50;}','f((A<int>*)nullptr)'),
'ttp2':('template<class T,class U=int> struct A{};','template<class T> constexpr int f(T*){return 7;}','template<template<class> class P,class T> constexpr int f(P<T>*){return 50;}','f((A<int>*)nullptr)'),
'refref':('struct S{};','constexpr int f(const S&){return 7;}','constexpr int f(S){return 50;}','f(S{})'),
'nullb':('','constexpr int f(bool){return 7;}','constexpr int f(...){return 50;}','f(nullptr)'),
'int128':('','constexpr int f(long){return 7;}','constexpr int f(__int128){return 50;}','f(1L)'),
'vol':('','template<class T> constexpr int f(const T&){return 7;}','template<class T> constexpr int f(T&&){return 50;}','f(7)'),
'ptrsize':('int q[3];','template<class T> constexpr int f(T*){return 7;}','template<class T,int N> constexpr int f(T(&)[N]){return 50;}','f(q)'),
'nontypeauto':('template<int N> struct I{};','template<auto N> constexpr int f(I<N>){return 7;}','template<int N> constexpr int f(I<N>){return 50;}','f(I<1>{})'),
'nontypelong':('template<int N> struct I{};','constexpr int f(...){return 7;}','template<long N> constexpr int f(I<N>){return 50;}','f(I<1>{})'),
'mutable_lambda':('','constexpr int f(int(*)()){return 7;}','template<class T> constexpr int f(T){return 50;}','f([]{return 1;})'),
'cv_array':('','constexpr int f(const char*){return 7;}','constexpr int f(char*){return 50;}','f("a")'),
'dep_name':('template<class T> struct W{ using t=T; };','template<class T> constexpr int f(T){return 7;}','template<class T> constexpr int f(typename W<T>::t){return 50;}','f(1)'),
}
for n,(c,a,b,call) in C.items():
    src=f'{c}\n{a}\nnamespace other {{ {b} }}\nint main() {{ constexpr int k = [] {{ using namespace other; return {call}; }}(); return k; }}\n'
    open('t.cpp','w').write(src); o=[]
    for cc in('clang++-19','g++-14'):
        r=subprocess.run([cc,'-std=c++20','-w','t.cpp','-o','t'],capture_output=True,text=True)
        o.append(subprocess.run(['./t']).returncode if r.returncode==0 else r.stderr.splitlines()[0][:110])
    print('**' if o[0]!=o[1] and o[0]==7 else '  ',n,o)
