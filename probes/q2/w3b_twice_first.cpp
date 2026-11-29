int f(int);
#ifdef B
char f(long);
#endif
#define NAME S1
#include "h.inc"
#undef NAME
#ifndef B
char f(long);
#endif
#define NAME S2
#include "h.inc"
#undef NAME
template <class T> requires (sizeof(f(T())) == 1) struct S1 {};
template <class T> requires (sizeof(f(T())) == 1) struct S2 {};
//@file h.inc
template <class T> requires (sizeof(f(T())) == 1) struct NAME;
