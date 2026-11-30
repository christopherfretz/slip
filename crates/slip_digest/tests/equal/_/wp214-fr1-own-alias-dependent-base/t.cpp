#include "side.h"
// WP-214 fix round 1 variant: the alias member `A(1)` (A, dependent at the definition) vs `Bb<T>(1)` (B), in a class with a dependent base T whose instantiation T1 declares its own A. The class-scope step finds S::A before any base (clang 19: Bb=1 on both sides).
template<class U> struct Bb { int w = 0; Bb() {} Bb(int) { w = 1; } };
#ifdef B
template<class T> struct S : T, Bb<T> { using A = Bb<T>; S() : Bb<T>(1) {} };
#else
template<class T> struct S : T, Bb<T> { using A = Bb<T>; S() : A(1) {} };
#endif
struct T1 { typedef int A; };
S<T1> s;
