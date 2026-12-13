#include "side.h"
// A dependent alias has the same digest when its defaulted argument is
// explicit, including when that argument precedes an empty trailing pack.
template<class T, class U> struct X {};
template<class T, class U = int> using A = X<T, U>;
template<class T, class U, class... P> struct W {};
template<class T, class U = long, class... P> using Wa = W<T, U, P...>;
#ifdef B
template<class T> void f(A<T, int>);
template<class T> struct S { A<T, int> m; Wa<T, long> a; Wa<T, long, char> b; };
#else
template<class T> void f(A<T>);
template<class T> struct S { A<T> m; Wa<T> a; Wa<T, long, char> b; };
#endif
