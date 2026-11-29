int f(int);
#ifdef B
char f(long);
#endif
namespace ns {
template <class T> requires
#include "req.inc"
struct S;
template <class T> requires
#include "req.inc"
struct S2;
}
#ifndef B
char f(long);
#endif
namespace ns {
template <class T> requires (sizeof(f(T())) == 1) struct S {};
template <class T> requires (sizeof(f(T())) == 1) struct S2 {};
}
//@file req.inc
(sizeof(f(T())) == 1)
