// e15: a dropped odr-use of a template's static data member / variable template
// instantiates its definition, whose dynamic initializer runs at start-up.
#include <cstdio>
constexpr bool K = true;
int hits = 0;
int reg() { ++hits; return 1; }
template <class T> struct R { static int r; };
template <class T> int R<T>::r = reg();
template <class T> int vt = reg();
#if EDIT
int f1() { return 1; }
int f2() { return 1; }
int f3() { return 1; }
#else
int f1() { return K ? 1 : R<int>::r; }
int f2() { if (K) return 1; else return vt<long>; }
int f3() { return K ? 1 : R<char>::r + 0; }
#endif
int main() { printf("EDIT=%d hits=%d f=%d\n", EDIT, hits, f1() + f2() + f3()); }
