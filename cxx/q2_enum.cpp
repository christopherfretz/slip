#include <cstdio>
namespace u { enum E { e0 }; inline int* operator+(int* p, E) { puts("  u::operator+(int*, E) [user]"); return p; } }
using EE = u::E;
template <class T> T* h1(T* p, EE e) { return p + e; }
template <class T> T* h2(T* p) { decltype(u::e0) e = u::e0; return p + e; }
template <class T> T* h3(T* p) { auto e = u::e0; return p + e; }
int main() { int i; puts("typedef:"); h1(&i, u::e0); puts("decltype:"); h2(&i); puts("auto:"); h3(&i); }
