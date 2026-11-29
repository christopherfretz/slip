int f(int);
#ifdef B
char f(long);
#endif
int other(int);
int keep() { return other(1); }
namespace ns {
#include "l1.inc"
requires (sizeof(f(T())) == 1) struct S;
}
namespace ns {
template <class T> requires (sizeof(f(T())) == 1) struct S {};
}
