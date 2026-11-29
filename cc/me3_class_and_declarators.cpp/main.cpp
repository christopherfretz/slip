int f(int);
#ifdef B
char f(long);
#endif
template <class T> struct O { struct S { decltype(f(T())) m(); int q; } s1, *s2; int k; };
#ifndef B
char f(long);
#endif
template <class T> decltype(f(T())) O<T>::S::m() { return 0; }
