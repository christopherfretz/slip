#include "side.h"
// digest-kinds §4.4 "Spellings", rule 1 (WP-802): the two spellings of `f` have one canonical type, and one keeps the alignment 4.
template <int N> struct A {};
enum E : int;
#ifdef B
enum __attribute__((aligned(16))) E : int {};
#endif
template <class T> void f(A<sizeof(T) + alignof(E)>);
#ifndef B
enum __attribute__((aligned(16))) E : int {};
#endif
