int f(int);
#ifdef B
char f(long);
#endif
namespace ns {
template <class T> requires
#include "req.inc"
struct S;
}
#ifndef B
char f(long);
#endif
namespace ns {
template <class T> requires (sizeof(f(T())) == 1) struct S {};
}
//@file req.inc
(sizeof(f(T())) == 1)
