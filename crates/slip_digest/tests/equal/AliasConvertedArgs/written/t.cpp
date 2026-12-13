#include "side.h"
// Review probe (WP-5197): a dependent alias specialisation that writes its
// defaulted argument and one that takes the default are the same type; the
// alias is sugar (spec/digest.md §1 rule 2), so the digests are equal.
template<class T, class U> struct X {};
template<class T, class U = int> using A = X<T, U>;
#ifdef B
template<class T> void f(A<T, int>);
template<class T> struct S { A<T, int> m; };
#else
template<class T> void f(A<T>);
template<class T> struct S { A<T> m; };
#endif
