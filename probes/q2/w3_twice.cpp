int f(int);
#define NAME S1
#include "h.inc"
#undef NAME
#ifdef B
char f(long);
#endif
#define NAME S2
#include "h.inc"
#undef NAME
#ifndef B
char f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct S1 {};
template <class T> requires (sizeof(f(T())) == 1) struct S2 {};
#ifdef PROOF
#endif
//@file h.inc
template <class T> requires (sizeof(f(T())) == 1) struct NAME;
