int f(int);
#ifdef B
char f(long);
#endif
namespace ns {
#include "head.inc"
requires (sizeof(f(T())) == 1) struct S;
}
#ifndef B
char f(long);
#endif
namespace ns {
template <class T> requires (sizeof(f(T())) == 1) struct S {};
}
//@file head.inc
template <class T>
