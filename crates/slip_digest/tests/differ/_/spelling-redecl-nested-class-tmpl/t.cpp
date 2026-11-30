// std: c++20
#include "side.h"
// WP-122 FR2 S1 (probe q4g_nested_class_tmpl.cpp): nested class template and
// explicit specialisation of a member template whose in-class redeclaration
// in `O<char>` was `made_by_instantiation`; Rule 13 must skip instantiated
// redeclarations (`!made_by_instantiation(w, x)`).
char f(int);
template<class T> struct O { template<class U> struct I; template<class U> static auto g(U u) -> decltype(f(u)); };
#ifdef B
long f(long);
#endif
template<class T> template<class U> struct O<T>::I { decltype(f(U())) x; };
template<class T> template<class U> auto O<T>::g(U u) -> decltype(f(u)) { return f(u); }
O<int>::I<long> x;
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)O<int>::g(1) + (int)O<char>::g(1); }
