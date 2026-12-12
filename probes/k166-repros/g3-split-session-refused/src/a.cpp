#include "own.h"
namespace legacy {
template<class T> struct R { static int h; int f(); struct I { static int k; }; enum E { e0 }; friend int g(R) { return 2; } };
template<class T> int R<T>::h = 0;
template<class T> int R<T>::f() { return h; }
template<class T> int R<T>::I::k = 0;
int m() { R<int> r; return g(r) + R<int>::h + r.f() + R<int>::I::k + R<int>::e0; }
}
template struct legacy::R<char>;
int u() { return legacy::R<long>::h + legacy::m(); }
