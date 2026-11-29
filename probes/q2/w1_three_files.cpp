int f(int);
#ifdef B
char f(long);
#endif
namespace ns {
#include "a.inc"
#include "b.inc"
struct S;
}
#ifndef B
char f(long);
#endif
namespace ns {
template <class T> requires (sizeof(f(T())) == 1) struct S {};
}
//@file a.inc
template <class T>
//@file b.inc
requires (sizeof(f(T())) == 1)
