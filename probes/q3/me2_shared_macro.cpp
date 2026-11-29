int f(int);
#ifdef B
char f(long);
#endif
#define TWO(a, b) decltype(f(T())) a(), b();
template <class T> struct C { TWO(g, h) int k = 0; };
#ifndef B
char f(long);
#endif
template <class T> decltype(f(T())) C<T>::g() { return 0; }
template <class T> decltype(f(T())) C<T>::h() { return 0; }
