D='#pragma once\nnamespace legacy { extern "C" inline int w(int); }\nnamespace %s { extern "C" inline int w(int); }\n'
B='''#include "dep/d.h"
namespace legacy { extern "C" inline int w(int a) { return a; } }
namespace legacy {
template <class T> int k(T t) { return w(t); }
template <class T> int k2(T t) { return k(t) + 1; }
template <class T> int k3(T t) { return k2(t) + 1; }
template <> inline int k3<long>(long t) { return 40; }
template <class T> int other(T t) { return 5; }
template <class T> struct S { int m(T t) { return w(t); } };
int plain() { return w(3); }
int g() { return k3(1) + k3(1L) + other(2) + plain() + S<int>().m(2); }
}
int main() { return legacy::g(); }
'''
CASES={}
for n,x in(('dest','acme'),):
    f={'dep/d.h':D%x,'m.cpp':B}
    CASES['chain-'+n]=dict(files=f)
    CASES['chain-k-'+n]=dict(files=f,policy='stay legacy::k\n')
    CASES['chain-kS-'+n]=dict(files=f,policy='stay legacy::k\nstay legacy::S\n')
    CASES['chain-all-'+n]=dict(files=f,policy='stay legacy::k\nstay legacy::k2\nstay legacy::k3\nstay legacy::S\n')
