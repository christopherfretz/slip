#include "side.h"
// digest-kinds §4.4 "Spellings", rule 5 (WP-802): as `alignof-kept-in-a-dependent-type`, but nothing else in the type is left out of its profile, so the kept alignment alone must mark it.
template <int N> struct A {};
enum E : int;
#ifdef B
enum __attribute__((aligned(16))) E : int {};
#endif
template <class T> void f(A<sizeof(T(alignof(E)))>);
#ifndef B
enum __attribute__((aligned(16))) E : int {};
#endif
